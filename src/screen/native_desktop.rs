//! Windows and Linux capture through xcap: DXGI/GDI on Windows, X11 (XCB) on Linux,
//! and the desktop portal or wlroots screencopy under Wayland.
use anyhow::{Context, Result, anyhow, ensure};
use egui::{Rect, pos2, vec2};
use image::RgbaImage;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
use winit::{
    dpi::{LogicalSize, PhysicalPosition},
    monitor::MonitorHandle,
    window::{Fullscreen, Window},
};

/// A display in physical pixels of the virtual desktop.
#[derive(Clone, Copy, Debug)]
pub struct Display {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f32,
}
impl PartialEq for Display {
    fn eq(&self, other: &Self) -> bool {
        (self.x, self.y) == (other.x, other.y)
    }
}
impl From<&MonitorHandle> for Display {
    fn from(m: &MonitorHandle) -> Self {
        Self {
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor() as f32,
        }
    }
}

/// Pointer position on the virtual desktop, when the system tells.
fn pointer() -> Option<(i32, i32)> {
    #[cfg(target_os = "windows")]
    {
        let mut p = windows::Win32::Foundation::POINT::default();
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) }.ok()?;
        Some((p.x, p.y))
    }
    #[cfg(target_os = "linux")]
    {
        use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};
        // Wayland does not reveal the pointer outside our own surfaces.
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return None;
        }
        let (conn, screen) = x11rb::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let reply = conn.query_pointer(root).ok()?.reply().ok()?;
        Some((i32::from(reply.root_x), i32::from(reply.root_y)))
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    None
}

impl Display {
    pub fn all(window: &Window) -> Vec<Self> {
        window.available_monitors().map(|m| (&m).into()).collect()
    }
    pub fn under_pointer(displays: &[Self]) -> Option<usize> {
        let (px, py) = pointer()?;
        displays.iter().position(|d| {
            (d.x..d.x + d.width as i32).contains(&px) && (d.y..d.y + d.height as i32).contains(&py)
        })
    }
    pub fn current(window: &Window) -> Result<Self> {
        let all = Self::all(window);
        if let Some(i) = Self::under_pointer(&all) {
            return Ok(all[i]);
        }
        window
            .current_monitor()
            .or_else(|| window.primary_monitor())
            .or_else(|| window.available_monitors().next())
            .map(|m| (&m).into())
            .ok_or_else(|| anyhow!("Aucun écran détecté."))
    }
    pub fn bounds(self) -> Rect {
        Rect::from_min_size(
            egui::Pos2::ZERO,
            vec2(self.width as f32, self.height as f32) / self.scale,
        )
    }
    pub fn pixels(self) -> [u32; 2] {
        [self.width, self.height]
    }
    fn monitor(self, window: &Window) -> Option<MonitorHandle> {
        window
            .available_monitors()
            .find(|m| Display::from(m) == self)
    }
    fn capture_source(self) -> Result<xcap::Monitor> {
        let cx = self.x + self.width as i32 / 2;
        let cy = self.y + self.height as i32 / 2;
        if let Ok(m) = xcap::Monitor::from_point(cx, cy) {
            return Ok(m);
        }
        xcap::Monitor::all()
            .map_err(|e| anyhow!("Écran inaccessible : {e}"))?
            .into_iter()
            .find(|m| m.x().ok() == Some(self.x) && m.y().ok() == Some(self.y))
            .context("Écran introuvable")
    }
    /// Full screen over this display, or the small recording bar near its top.
    pub fn present(self, window: &Window, compact: bool) {
        exclude_from_capture(window, compact);
        if compact {
            window.set_fullscreen(None);
            let _ = window.request_inner_size(LogicalSize::new(308., 50.));
            let bar = (308. * self.scale) as i32;
            window.set_outer_position(PhysicalPosition::new(
                self.x + (self.width as i32 - bar) / 2,
                self.y + (54. * self.scale) as i32,
            ));
        } else {
            window.set_fullscreen(Some(Fullscreen::Borderless(self.monitor(window))));
            let _ =
                window.request_inner_size(winit::dpi::PhysicalSize::new(self.width, self.height));
        }
        window.set_visible(true);
        window.focus_window();
        window.request_redraw();
    }
}

/// Keeps the recording bar out of the video on Windows 10 2004 and later.
fn exclude_from_capture(window: &Window, on: bool) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};
        use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = window.window_handle()
            && let RawWindowHandle::Win32(h) = handle.as_raw()
        {
            let affinity = if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
            let _ = unsafe { SetWindowDisplayAffinity(HWND(h.hwnd.get() as *mut _), affinity) };
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (window, on);
}

/// Windows of other applications on `screen`, front to back, in display points.
pub fn windows(screen: Display) -> Vec<Rect> {
    let pid = std::process::id();
    let Ok(mut list) = xcap::Window::all() else {
        return vec![];
    };
    list.retain(|w| {
        w.pid().is_ok_and(|p| p != pid)
            && !w.is_minimized().unwrap_or(true)
            && w.width().unwrap_or(0) > 40
            && w.height().unwrap_or(0) > 40
    });
    list.sort_by_key(|w| std::cmp::Reverse(w.z().unwrap_or(0)));
    let area = screen.bounds();
    list.iter()
        .filter_map(|w| {
            let min = pos2(
                (w.x().ok()? - screen.x) as f32,
                (w.y().ok()? - screen.y) as f32,
            ) / screen.scale;
            let size = vec2(w.width().ok()? as f32, w.height().ok()? as f32) / screen.scale;
            let r = Rect::from_min_size(min, size).intersect(area);
            (r.width() > 20. && r.height() > 20.).then_some(r)
        })
        .collect()
}

/// Other displays stay visible but frozen; only macOS darkens them.
pub struct Dim;
pub fn dim(_: &[Display], _: Display) -> Dim {
    Dim
}

pub fn reset(window: &Window) {
    exclude_from_capture(window, false);
    window.set_fullscreen(None);
    let _ = window.request_inner_size(LogicalSize::new(442., 632.));
    window.set_cursor(winit::window::CursorIcon::Default);
}

/// Windows and X11 need no permission. Wayland asks through the portal on first use.
pub fn permission() -> bool {
    true
}

pub struct Frames {
    pub windows: Vec<Rect>,
    pub rx: Receiver<RgbaImage>,
    pub interrupted: Receiver<()>,
    running: Arc<AtomicBool>,
}
impl Drop for Frames {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl Frames {
    /// Grabs `rect` (display points) at `fps`, scaled to `width`×`height` pixels.
    /// xcap draws no pointer, so `cursor` has no effect here.
    pub fn start(
        screen: Display,
        rect: Rect,
        [width, height]: [u32; 2],
        fps: i32,
        _cursor: bool,
    ) -> Result<Self> {
        ensure!(
            width > 0 && height > 0 && u64::from(width) * u64::from(height) <= 40_000_000,
            "Résolution hors limites"
        );
        // Fail early; the handle itself is not Send on Windows.
        screen.capture_source()?;
        let r = rect.intersect(screen.bounds());
        let px = |v: f32| (v * screen.scale).round().max(0.) as u32;
        let (x, y) = (px(r.min.x), px(r.min.y));
        let w = px(r.width()).min(screen.width.saturating_sub(x)).max(1);
        let h = px(r.height()).min(screen.height.saturating_sub(y)).max(1);
        let whole = x == 0 && y == 0 && w == screen.width && h == screen.height;
        let (tx, rx) = mpsc::sync_channel(2);
        let (stop_tx, interrupted) = mpsc::channel();
        let running = Arc::new(AtomicBool::new(true));
        let alive = running.clone();
        let windows = windows(screen);
        let period = Duration::from_secs_f64(1. / f64::from(fps.max(1)));
        std::thread::spawn(move || {
            let Ok(source) = screen.capture_source() else {
                let _ = stop_tx.send(());
                return;
            };
            let mut failures = 0;
            while alive.load(Ordering::Relaxed) {
                let tick = Instant::now();
                let shot = if whole {
                    source.capture_image()
                } else {
                    source.capture_region(x, y, w, h)
                };
                match shot {
                    Ok(img) => {
                        failures = 0;
                        let img = if img.dimensions() == (width, height) {
                            img
                        } else {
                            image::imageops::resize(
                                &img,
                                width,
                                height,
                                image::imageops::FilterType::Triangle,
                            )
                        };
                        match tx.try_send(img) {
                            Ok(()) | Err(mpsc::TrySendError::Full(_)) => {}
                            Err(mpsc::TrySendError::Disconnected(_)) => break,
                        }
                    }
                    Err(_) => {
                        failures += 1;
                        if failures > 10 {
                            let _ = stop_tx.send(());
                            break;
                        }
                    }
                }
                std::thread::sleep(period.saturating_sub(tick.elapsed()));
            }
        });
        Ok(Self {
            windows,
            rx,
            interrupted,
            running,
        })
    }
}

#[cfg(test)]
pub fn test_display() -> Display {
    Display {
        x: -1024,
        y: 0,
        width: 2048,
        height: 1536,
        scale: 2.,
    }
}
