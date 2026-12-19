//! ScreenCaptureKit callbacks only live during the requested still/recording.
use anyhow::{Context, Result, anyhow, ensure};
use block2::RcBlock;
use egui::{Rect, pos2, vec2};
use image::RgbaImage;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSApplication, NSEvent, NSScreen, NSView, NSWindow, NSWindowCollectionBehavior as Behavior,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::*;
use objc2_foundation::{NSArray, NSError, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize};
use objc2_screen_capture_kit::*;
use std::{
    sync::mpsc::{self, Receiver, SyncSender},
    time::Duration,
};
use winit::{
    platform::macos::MonitorHandleExtMacOS,
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

#[derive(Clone, Copy, Debug)]
pub struct Display {
    id: u32,
    /// AppKit frame: bottom-left origin, in points.
    frame: NSRect,
    /// Top-left corner in global Core Graphics coordinates.
    top_left: (f64, f64),
    scale: f32,
}
impl PartialEq for Display {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Display {
    /// Every connected display.
    pub fn all(window: &Window) -> Vec<Self> {
        let screens = NSScreen::screens(MainThreadMarker::new().unwrap());
        // Core Graphics measures from the top of the primary display.
        let main_height = screens.iter().next().map_or(0., |s| s.frame().size.height);
        window
            .available_monitors()
            .filter_map(|monitor| {
                let screen = screens
                    .iter()
                    .find(|s| Some(Retained::as_ptr(s).cast_mut().cast()) == monitor.ns_screen())?;
                let f = screen.frame();
                Some(Self {
                    id: monitor.native_id(),
                    frame: f,
                    top_left: (f.origin.x, main_height - f.origin.y - f.size.height),
                    scale: screen.backingScaleFactor() as f32,
                })
            })
            .collect()
    }
    /// Index of the display under the pointer.
    pub fn under_pointer(displays: &[Self]) -> Option<usize> {
        let mouse = NSEvent::mouseLocation();
        displays.iter().position(|d| {
            let f = d.frame;
            (f.origin.x..f.origin.x + f.size.width).contains(&mouse.x)
                && (f.origin.y..f.origin.y + f.size.height).contains(&mouse.y)
        })
    }
    pub fn current(window: &Window) -> Result<Self> {
        let all = Self::all(window);
        Self::under_pointer(&all)
            .map(|i| all[i])
            .ok_or_else(|| anyhow!("Écran du pointeur introuvable."))
    }
    pub fn bounds(self) -> Rect {
        Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(self.frame.size.width as f32, self.frame.size.height as f32),
        )
    }
    pub fn pixels(self) -> [u32; 2] {
        let d = self.bounds().size() * self.scale;
        [d.x.round() as u32, d.y.round() as u32]
    }
    pub fn present(self, window: &Window, compact: bool) {
        let panel = panel(window);
        let mut f = self.frame;
        if compact {
            f.origin.x += (f.size.width - 308.) * 0.5;
            f.origin.y += f.size.height - 104.;
            f.size = NSSize::new(308., 50.);
        }
        panel.setHasShadow(compact);
        let spaces = if compact {
            Behavior::CanJoinAllSpaces
        } else {
            Behavior::MoveToActiveSpace
        };
        panel.setCollectionBehavior(spaces | Behavior::FullScreenAuxiliary | Behavior::Transient);
        panel.setLevel(101);
        panel.setFrame_display(f, false);
        window.set_visible(true);
        let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
        app.unhideWithoutActivation();
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        panel.makeKeyAndOrderFront(None);
        window.request_redraw();
    }
}
/// Windows of other applications on `screen`, front to back, in display
/// points. Core Graphics keeps the stacking order, unlike ScreenCaptureKit.
pub fn windows(screen: Display) -> Vec<Rect> {
    use objc2::runtime::AnyObject;
    use objc2_core_graphics::{CGWindowListCopyWindowInfo, CGWindowListOption};
    use objc2_foundation::{NSDictionary, NSNumber, NSString};
    let Some(list) = CGWindowListCopyWindowInfo(
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements,
        0,
    ) else {
        return vec![];
    };
    // A CFArray of CFDictionary is toll-free bridged to NSArray<NSDictionary>.
    let list: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*(objc2_core_foundation::CFRetained::as_ptr(&list).as_ptr() as *const _) };
    let number = |d: &NSDictionary<NSString, AnyObject>, key: &str| {
        d.objectForKey(&NSString::from_str(key))
            .and_then(|o| o.downcast::<NSNumber>().ok())
            .map(|n| n.doubleValue())
    };
    let pid = f64::from(std::process::id());
    let bounds = screen.bounds();
    list.iter()
        .filter(|w| {
            // Layer 0 holds app windows; a few low layers hold floating panels.
            number(w, "kCGWindowLayer").is_some_and(|l| (0. ..=8.).contains(&l))
                && number(w, "kCGWindowOwnerPID") != Some(pid)
                && number(w, "kCGWindowAlpha").is_none_or(|a| a > 0.05)
        })
        .filter_map(|w| {
            let b = w
                .objectForKey(&NSString::from_str("kCGWindowBounds"))?
                .downcast::<NSDictionary>()
                .ok()?;
            let b: &NSDictionary<NSString, AnyObject> = unsafe { b.cast_unchecked() };
            let r = Rect::from_min_size(
                pos2(
                    (number(b, "X")? - screen.top_left.0) as f32,
                    (number(b, "Y")? - screen.top_left.1) as f32,
                ),
                vec2(number(b, "Width")? as f32, number(b, "Height")? as f32),
            );
            Some(r.intersect(bounds))
        })
        .filter(|r| r.width() > 25. && r.height() > 25.)
        .collect()
}

/// Darkens the displays other than the one being framed. Clicks there are
/// absorbed, so other apps cannot take the focus while framing.
pub struct Dim(Vec<Retained<NSWindow>>);
impl Drop for Dim {
    fn drop(&mut self) {
        for w in &self.0 {
            w.orderOut(None);
        }
    }
}
pub fn dim(displays: &[Display], active: Display) -> Dim {
    use objc2_app_kit::{NSBackingStoreType, NSColor, NSWindowStyleMask};
    let mtm = MainThreadMarker::new().unwrap();
    let veil = NSColor::colorWithSRGBRed_green_blue_alpha(0.05, 0.055, 0.094, 0.58);
    Dim(displays
        .iter()
        .filter(|d| **d != active)
        .map(|d| {
            // A borderless window never becomes key, so the overlay keeps the focus.
            let w = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    mtm.alloc::<NSWindow>(),
                    d.frame,
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            unsafe { w.setReleasedWhenClosed(false) };
            w.setOpaque(false);
            w.setBackgroundColor(Some(&veil));
            w.setHasShadow(false);
            w.setLevel(100);
            w.setCollectionBehavior(
                Behavior::MoveToActiveSpace | Behavior::FullScreenAuxiliary | Behavior::Transient,
            );
            w.orderFrontRegardless();
            w
        })
        .collect())
}

fn panel(window: &Window) -> Retained<NSWindow> {
    let RawWindowHandle::AppKit(raw) = window.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    // Called on the main thread while winit owns the view.
    unsafe { raw.ns_view.cast::<NSView>().as_ref() }
        .window()
        .unwrap()
}
pub fn reset(window: &Window) {
    let win = panel(window);
    win.setLevel(3);
    win.setHasShadow(true);
    win.setContentSize(NSSize::new(442., 632.));
    window.set_cursor(winit::window::CursorIcon::Default);
}

/// Checks the permission without showing any system prompt.
pub fn permission() -> bool {
    objc2_core_graphics::CGPreflightScreenCaptureAccess()
}

// The completion hands off a retained immutable snapshot to one worker.
// It is not accessed again on the callback queue.
struct Snapshot(Retained<SCShareableContent>);
unsafe impl Send for Snapshot {}
fn content(own_only: bool) -> Result<Retained<SCShareableContent>> {
    let (tx, rx) = mpsc::channel();
    let reply = RcBlock::new(move |ptr: *mut SCShareableContent, _: *mut NSError| {
        let _ = tx.send(unsafe { Retained::retain(ptr) }.map(Snapshot));
    });
    unsafe {
        if own_only {
            ensure!(
                objc2::available!(macos = 14.4),
                "La vérification isolée nécessite macOS 14.4"
            );
            SCShareableContent::getCurrentProcessShareableContentWithCompletionHandler(&reply);
        } else {
            SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(true,true,&reply);
        }
    };
    Ok(rx
        .recv_timeout(Duration::from_secs(8))?
        .context("Accès à l’écran refusé par macOS.")?
        .0)
}

pub struct Frames {
    pub windows: Vec<Rect>,
    pub rx: Receiver<RgbaImage>,
    stream: Retained<SCStream>,
    _sink: Retained<Sink>,
    pub interrupted: Receiver<()>,
}
impl Drop for Frames {
    fn drop(&mut self) {
        unsafe { self.stream.stopCaptureWithCompletionHandler(None) }
    }
}

impl Frames {
    pub fn start(
        screen: Display,
        rect: Rect,
        [width, height]: [u32; 2],
        fps: i32,
        cursor: bool,
    ) -> Result<Self> {
        ensure!(
            width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 40_000_000,
            "Résolution hors limites"
        );
        let all = content(false)?;
        // Objects and sample queue are retained by the stream. All rects are
        // display-local points, while width and height are output pixels.
        unsafe {
            let display = all
                .displays()
                .iter()
                .find(|d| d.displayID() == screen.id)
                .context("Écran déconnecté")?;
            let pid = std::process::id() as i32;
            let own: Vec<_> = all
                .applications()
                .iter()
                .filter(|a| a.processID() == pid)
                .collect();
            let windows = windows(screen);
            let filter = if own.is_empty() {
                let ours: Vec<_> = all
                    .windows()
                    .iter()
                    .filter(|w| w.owningApplication().is_some_and(|a| a.processID() == pid))
                    .collect();
                ensure!(
                    !cursor || !ours.is_empty(),
                    "Impossible d’exclure les commandes de capture."
                );
                SCContentFilter::initWithDisplay_excludingWindows(
                    SCContentFilter::alloc(),
                    &display,
                    &NSArray::from_retained_slice(&ours),
                )
            } else {
                SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                    SCContentFilter::alloc(),
                    &display,
                    &NSArray::from_retained_slice(&own),
                    &NSArray::new(),
                )
            };
            Self::with_filter(filter, windows, rect, [width, height], fps, cursor)
        }
    }
    fn with_filter(
        filter: Retained<SCContentFilter>,
        windows: Vec<Rect>,
        rect: Rect,
        [width, height]: [u32; 2],
        fps: i32,
        cursor: bool,
    ) -> Result<Self> {
        // All dimensions come from validated rectangles. Keep the receiver alive until stop.
        unsafe {
            let cfg = SCStreamConfiguration::new();
            cfg.setSourceRect(NSRect::new(
                NSPoint::new(rect.left() as _, rect.top() as _),
                NSSize::new(rect.width() as _, rect.height() as _),
            ));
            cfg.setWidth(width as usize);
            cfg.setHeight(height as usize);
            cfg.setShowsCursor(cursor);
            cfg.setQueueDepth(3);
            cfg.setMinimumFrameInterval(CMTime::new(1, fps));
            cfg.setPixelFormat(kCVPixelFormatType_32BGRA);
            cfg.setScalesToFit(true);
            if objc2::available!(macos = 14.0) {
                cfg.setPreservesAspectRatio(false);
            }
            let (tx, rx) = mpsc::sync_channel(2);
            let (failure, interrupted) = mpsc::channel();
            let sink: Retained<Sink> =
                msg_send![super(Sink::alloc().set_ivars((tx, failure))), init];
            let queue = dispatch2::DispatchQueue::new("app.cybercopy.frames", None);
            let stream = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &cfg,
                Some(ProtocolObject::from_ref(&*sink)),
            );
            stream
                .addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*sink),
                    SCStreamOutputType::Screen,
                    Some(&queue),
                )
                .map_err(|_| anyhow!("Flux d’écran indisponible"))?;
            let frames = Self {
                windows,
                rx,
                stream,
                _sink: sink,
                interrupted,
            };
            let (tx, ready) = mpsc::channel();
            let reply = RcBlock::new(move |error: *mut NSError| {
                let _ = tx.send(error.is_null());
            });
            frames
                .stream
                .startCaptureWithCompletionHandler(Some(&reply));
            ensure!(
                ready.recv_timeout(Duration::from_secs(6))?,
                "macOS a refusé la capture."
            );
            Ok(frames)
        }
    }
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "CyberCopyFrameReceiver"]
    #[ivars = (SyncSender<RgbaImage>,mpsc::Sender<()>)]
    struct Sink;
    unsafe impl NSObjectProtocol for Sink {}
    unsafe impl SCStreamDelegate for Sink {
        #[unsafe(method(stream:didStopWithError:))]
        unsafe fn stopped(&self,_stream:&SCStream,_err:&NSError){let _=self.ivars().1.send(());}
    }
    unsafe impl SCStreamOutput for Sink {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        unsafe fn output(&self,_stream:&SCStream,sample:&CMSampleBuffer,_kind:SCStreamOutputType){
            if unsafe{sample.is_valid() && sample.data_is_ready()}
                && let Some(buf)=unsafe{sample.image_buffer()}
                && let Some(frame)=copy_frame(&buf) {
                let _=self.ivars().0.try_send(frame);
            }
        }
    }
);

fn copy_frame(buf: &CVPixelBuffer) -> Option<RgbaImage> {
    let w = CVPixelBufferGetWidth(buf);
    let h = CVPixelBufferGetHeight(buf);
    let stride = CVPixelBufferGetBytesPerRow(buf);
    let flags = CVPixelBufferLockFlags::ReadOnly;
    if CVPixelBufferGetPixelFormatType(buf) != kCVPixelFormatType_32BGRA
        || w == 0
        || h == 0
        || w.checked_mul(h)? > 40_000_000
        || stride < w * 4
    {
        return None;
    }
    // Lock encloses every read of the borrowed, possibly padded BGRA surface.
    unsafe {
        if CVPixelBufferLockBaseAddress(buf, flags) != 0 {
            return None;
        }
        let base = CVPixelBufferGetBaseAddress(buf).cast::<u8>();
        let pixels = if base.is_null() {
            None
        } else {
            let mut out = RgbaImage::new(w as _, h as _);
            for (i, dst) in out.as_mut().chunks_exact_mut(w * 4).enumerate() {
                dst.copy_from_slice(std::slice::from_raw_parts(base.add(i * stride), w * 4));
                for px in dst.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                    px[3] = 255;
                }
            }
            Some(out)
        };
        CVPixelBufferUnlockBaseAddress(buf, flags);
        pixels
    }
}

// Explicit demo self-test with the current process as the only eligible source.
pub fn verify(window: &Window, proxy: winit::event_loop::EventLoopProxy<crate::Event>) {
    let id = panel(window).windowNumber() as u32;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        let result = objc2::rc::autoreleasepool(|_| -> Result<()> {
            super::ocr::reads_synthetic_text()?;
            eprintln!("OCR sur texte synthétique validé");
            let snapshot = content(true)?;
            let filter = unsafe {
                let target = snapshot
                    .windows()
                    .iter()
                    .find(|win| {
                        win.windowID() == id
                            && win
                                .owningApplication()
                                .is_some_and(|app| app.processID() == std::process::id() as i32)
                    })
                    .context("Fenêtre de démonstration introuvable")?;
                SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &target)
            };
            let rect = Rect::from_min_size(pos2(0., 0.), vec2(442., 632.));
            let frames = Frames::with_filter(filter, vec![], rect, [442, 632], 10, false)?;
            let frame = frames.rx.recv_timeout(Duration::from_secs(5))?;
            ensure!(
                frame.dimensions() == (442, 632)
                    && frame.pixels().any(|p| p[2] > 150 && p[0] < 130),
                "Image de démonstration incorrecte"
            );
            eprintln!("ScreenCaptureKit · fenêtre de démonstration validée");
            Ok(())
        });
        let _ = proxy.send_event(crate::Event::Verified(result));
    });
}

#[cfg(test)]
pub fn test_display() -> Display {
    Display {
        id: 0,
        frame: NSRect::new(NSPoint::new(-1024., -110.), NSSize::new(1024., 768.)),
        top_left: (-1024., 0.),
        scale: 2.,
    }
}
