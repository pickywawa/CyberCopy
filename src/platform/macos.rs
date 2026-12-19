use crate::history::{Clip, History, MAX_IMAGE, MIB, Settings};
use crate::privacy::{Capture, Source, domain};
use anyhow::{Result, bail, ensure};
use objc2::{
    MainThreadMarker,
    rc::{Retained, autoreleasepool},
};
use objc2_app_kit::{
    NSApplication, NSEvent, NSPasteboard, NSPasteboardAccessBehavior, NSScreen, NSView,
    NSWindowCollectionBehavior as Behavior,
};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSData, NSPoint, NSString};
use objc2_service_management::{SMAppService, SMAppServiceStatus};
use std::path::Path;
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub fn open_history(dir: &Path) -> Result<History> {
    use security_framework::passwords::{get_generic_password, set_generic_password};
    let path = dir.join("history.db");
    const SERVICE: &str = "app.cybercopy.history";
    let key = match get_generic_password(SERVICE, "local") {
        Ok(key) => key,
        Err(e) if e.code() == -25300 && !path.exists() => {
            let mut key = vec![0; 32];
            getrandom::fill(&mut key)
                .map_err(|_| anyhow::anyhow!("Génération de clé impossible"))?;
            set_generic_password(SERVICE, "local", &key)?;
            key
        }
        Err(e) => return Err(e.into()),
    };
    History::encrypted(&path, &key)
}

pub fn applications() -> Vec<(String, String)> {
    let mut apps = NSWorkspace::sharedWorkspace()
        .runningApplications()
        .iter()
        .filter(|a| a.activationPolicy() == NSApplicationActivationPolicy::Regular)
        .filter_map(|a| {
            Some((
                a.localizedName()?.to_string(),
                a.bundleIdentifier()?.to_string(),
            ))
        })
        .collect::<Vec<_>>();
    apps.sort();
    apps.dedup();
    apps
}

fn app_source(app: &NSRunningApplication) -> Source {
    Source {
        app: app
            .localizedName()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        bundle: app
            .bundleIdentifier()
            .map(|n| n.to_string())
            .unwrap_or_default(),
        site: None,
        estimated: true,
    }
}

fn source_metadata(
    pb: &NSPasteboard,
    has: impl Fn(&str) -> bool,
    private: bool,
    s: &Settings,
) -> Option<Source> {
    // Check both the declared application and the foreground estimate. Never look up
    // browser history or treat an arbitrary copied link as the page of origin.
    let mut source = Source::default();
    if !private
        && let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication()
        && app.processIdentifier() != std::process::id() as i32
    {
        source = app_source(&app);
        if source.excluded(s) {
            return None;
        }
    }
    let metadata = |key: &str| {
        if !has(key) {
            return None;
        }
        let value = pb.stringForType(&NSString::from_str(key))?;
        (value.length() <= 8192).then(|| value.to_string())
    };
    if let Some(bundle) = metadata("org.nspasteboard.source")
        && !bundle.is_empty()
        && bundle.len() < 256
        && bundle.contains('.')
        && bundle
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
    {
        if bundle != source.bundle {
            source.app = if private {
                String::new()
            } else {
                NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(
                    &bundle,
                ))
                .iter()
                .next()
                .and_then(|a| a.localizedName())
                .map(|n| n.to_string())
                .unwrap_or_default()
            };
            source.bundle = bundle;
        }
        source.estimated = false;
    }
    if source.excluded(s) {
        return None;
    }
    source.site = metadata("org.chromium.source-url").and_then(|raw| domain(&raw));
    if source.site.is_none()
        && has("public.html")
        && let Some(html) = pb.dataForType(&NSString::from_str("public.html"))
        && html.len() <= MIB
    {
        let bytes = html.to_vec();
        let header = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]);
        if header.starts_with("Version:") {
            source.site = header
                .lines()
                .take(12)
                .take_while(|line| !line.contains('<'))
                .find_map(|line| line.strip_prefix("SourceURL:").and_then(domain));
        }
    }
    Some(source)
}

pub struct Receipt(pub isize);

pub struct Board {
    pb: Retained<NSPasteboard>,
    last: isize,
    private: bool,
    exported: Option<tempfile::NamedTempFile>,
}

impl Board {
    pub fn new(private: bool) -> Result<Self> {
        let pb = if private {
            NSPasteboard::pasteboardWithUniqueName()
        } else {
            NSPasteboard::generalPasteboard()
        };
        Ok(Self {
            last: pb.changeCount(),
            exported: None,
            private,
            pb,
        })
    }
    pub fn skip(&mut self) {
        let version = self.pb.changeCount();
        if version != self.last {
            self.exported = None;
        }
        self.last = version;
    }
    pub fn expire_export(&mut self) {
        if self.exported.is_some() && self.pb.changeCount() != self.last {
            self.exported = None;
        }
    }
    pub fn poll(&mut self, s: &Settings) -> Result<Option<Capture>> {
        autoreleasepool(|_| {
            let version = self.pb.changeCount();
            if version == self.last {
                return Ok(None);
            }
            self.exported = None;
            self.last = version;
            if objc2::available!(macos = 15.4)
                && self.pb.accessBehavior() == NSPasteboardAccessBehavior::AlwaysDeny
            {
                bail!("Accès au presse-papiers refusé par macOS");
            }
            let Some(types) = self.pb.types() else {
                return Ok(None);
            };
            let has = |t: &str| types.containsObject(&NSString::from_str(t));
            if [
                "org.nspasteboard.TransientType",
                "org.nspasteboard.AutoGeneratedType",
                "public.file-url",
            ]
            .iter()
            .any(|t| has(t))
            {
                return Ok(None);
            }
            let marked = has("org.nspasteboard.ConcealedType") || has("com.agilebits.onepassword");
            if marked && (!s.texts || (s.detect_markers && !s.show_masked)) {
                return Ok(None);
            }
            let Some(source) = source_metadata(&self.pb, has, self.private, s) else {
                return Ok(None);
            };
            let mut clip = None;
            if s.images && !marked {
                for kind in ["public.png", "public.tiff", "public.jpeg"] {
                    if has(kind)
                        && let Some(data) = self.pb.dataForType(&NSString::from_str(kind))
                    {
                        ensure!(data.len() <= MAX_IMAGE, "Image de plus de 32 Mio ignorée");
                        clip = Some(Clip::Image(data.to_vec()));
                        break;
                    }
                }
            }
            let plain = "public.utf8-plain-text";
            if s.texts
                && clip.is_none()
                && has(plain)
                && let Some(t) = self.pb.stringForType(&NSString::from_str(plain))
            {
                ensure!(t.length() <= MIB, "Texte de plus de 1 Mio ignoré");
                let text = t.to_string();
                if !text.is_empty() {
                    clip = Some(Clip::Text(text));
                }
            }
            if self.pb.changeCount() != version {
                return Ok(None);
            }
            Ok(clip.map(|clip| Capture {
                clip,
                source,
                marked,
            }))
        })
    }

    pub fn restore_secret(&mut self, text: &str) -> Result<Receipt> {
        autoreleasepool(|_| {
            self.exported = None;
            self.pb.clearContents();
            let ok = self.pb.setString_forType(
                &NSString::from_str(""),
                &NSString::from_str("org.nspasteboard.ConcealedType"),
            ) && self.pb.setString_forType(
                &NSString::from_str(text),
                &NSString::from_str("public.utf8-plain-text"),
            );
            self.skip();
            ensure!(ok, "Écriture impossible");
            Ok(Receipt(self.last))
        })
    }

    pub fn restore(&mut self, clip: Clip) -> Result<Receipt> {
        self.publish(&clip)
    }
    pub fn publish(&mut self, clip: &Clip) -> Result<Receipt> {
        autoreleasepool(|_| {
            let file = match clip {
                Clip::Motion { format, bytes, .. } => Some(crate::screen::export(*format, bytes)?),
                _ => None,
            };
            self.pb.clearContents();
            let ok = match clip {
                Clip::Motion { format, bytes, .. } => {
                    let url = objc2_foundation::NSURL::from_path(
                        file.as_ref().unwrap().path(),
                        false,
                        None,
                    )
                    .and_then(|u| u.absoluteString())
                    .ok_or_else(|| anyhow::anyhow!("URL indisponible"))?;
                    let uti = if *format == crate::history::Format::Gif {
                        "com.compuserve.gif"
                    } else {
                        "public.mpeg-4"
                    };
                    self.pb
                        .setString_forType(&url, &NSString::from_str("public.file-url"))
                        && self.pb.setData_forType(
                            Some(&NSData::with_bytes(bytes)),
                            &NSString::from_str(uti),
                        )
                }
                Clip::Text(text) => self.pb.setString_forType(
                    &NSString::from_str(text),
                    &NSString::from_str("public.utf8-plain-text"),
                ),
                Clip::Image(bytes) => self.pb.setData_forType(
                    Some(&NSData::with_bytes(bytes)),
                    &NSString::from_str("public.png"),
                ),
            };
            self.skip();
            ensure!(ok, "Écriture dans le presse-papiers impossible");
            self.exported = file;
            Ok(Receipt(self.last))
        })
    }
}

pub fn login() -> Option<bool> {
    if !std::env::current_exe()
        .ok()?
        .to_string_lossy()
        .contains(".app/Contents/MacOS/")
    {
        return None;
    }
    // SMAppService is available from the bundle's deployment target (macOS 13).
    unsafe { Some(SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled) }
}

pub fn set_login(on: bool) -> Result<()> {
    unsafe {
        let service = SMAppService::mainAppService();
        if on && service.status() != SMAppServiceStatus::RequiresApproval {
            service
                .registerAndReturnError()
                .map_err(|_| anyhow::anyhow!("Inscription à la connexion impossible"))?;
        } else if !on {
            service
                .unregisterAndReturnError()
                .map_err(|_| anyhow::anyhow!("Désactivation impossible"))?;
        }
        if on && service.status() != SMAppServiceStatus::Enabled {
            bail!("Autorise CyberCopy dans Réglages Système → Général → Ouverture.");
        }
    }
    Ok(())
}

pub type Origin = (f64, f64);

/// Top-left corner of the popup on screen, to put it back in the same place.
pub fn top_left(window: &Window) -> (f64, f64) {
    let RawWindowHandle::AppKit(raw) = window.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    // Called on the main thread while winit owns the view.
    let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
    let f = view.window().unwrap().frame();
    (f.origin.x, f.origin.y + f.size.height)
}

/// Opens the privacy pane for `kind` after registering CyberCopy in its list.
pub fn open_privacy(kind: crate::ui::Permission) {
    use objc2_core_graphics::{CGRequestPostEventAccess, CGRequestScreenCaptureAccess};
    let pane = match kind {
        crate::ui::Permission::Accessibility => {
            CGRequestPostEventAccess();
            "Privacy_Accessibility"
        }
        crate::ui::Permission::ScreenRecording => {
            CGRequestScreenCaptureAccess();
            "Privacy_ScreenCapture"
        }
    };
    let _ = std::process::Command::new("/usr/bin/open")
        .arg(format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ))
        .status();
}

/// Starts the app bundle again once this process has exited. Returns false
/// outside a bundle (development binary).
pub fn relaunch() -> bool {
    let Some(bundle) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.ancestors().nth(3).map(Path::to_path_buf))
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
    else {
        return false;
    };
    std::process::Command::new("/bin/sh")
        .arg("-c")
        .arg(r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$0""#)
        .arg(bundle)
        .arg(std::process::id().to_string())
        .spawn()
        .is_ok()
}

/// Shows the popup, at `at` (top-left corner) when given.
pub fn show_at(window: &Window, from_tray: bool, at: Option<(f64, f64)>) {
    let mtm = MainThreadMarker::new().unwrap();
    let app = NSApplication::sharedApplication(mtm);
    let RawWindowHandle::AppKit(raw) = window.window_handle().unwrap().as_raw() else {
        unreachable!()
    };
    // The view is owned by the live winit window and used only on the main thread.
    let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() };
    let panel = view.window().unwrap();
    panel.setHasShadow(true);
    panel.setCollectionBehavior(
        Behavior::MoveToActiveSpace | Behavior::FullScreenAuxiliary | Behavior::Transient,
    );
    let mouse = NSEvent::mouseLocation();
    if let Some((x, y)) = at {
        panel.setFrameTopLeftPoint(NSPoint::new(x, y));
    } else if let Some(screen) = NSScreen::screens(mtm)
        .iter()
        .find(|s| {
            let f = s.frame();
            (f.origin.x..f.origin.x + f.size.width).contains(&mouse.x)
                && (f.origin.y..f.origin.y + f.size.height).contains(&mouse.y)
        })
        .or_else(|| NSScreen::mainScreen(mtm))
    {
        let r = screen.visibleFrame();
        let size = panel.frame().size;
        let dx = (r.size.width - size.width).max(0.);
        let dy = (r.size.height - size.height).max(0.);
        let x = if from_tray {
            (mouse.x - size.width / 2. - r.origin.x).clamp(0., dx)
        } else {
            dx / 2.
        };
        let y = if from_tray {
            (dy - 6.).max(0.)
        } else {
            dy / 2.
        };
        panel.setFrameTopLeftPoint(NSPoint::new(r.origin.x + x, r.origin.y + y + size.height));
    }
    app.unhideWithoutActivation();
    window.set_visible(true);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    panel.makeKeyAndOrderFront(None);
}
pub fn hide(window: &Window) {
    window.set_visible(false);
    NSApplication::sharedApplication(MainThreadMarker::new().unwrap()).hide(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_pasteboard_roundtrip() -> Result<()> {
        let mut b = Board::new(true)?;
        let s = Settings::default();
        let text = NSString::from_str("public.utf8-plain-text");
        let put = |b: &Board| {
            b.pb.clearContents();
            assert!(b.pb.setString_forType(&NSString::from_str("test à 📌"), &text));
        };
        put(&b);
        assert_eq!(b.poll(&s)?, Some(Clip::Text("test à 📌".into()).into()));
        assert_eq!(b.poll(&s)?, None);
        put(&b);
        b.pb.setString_forType(
            &NSString::from_str(""),
            &NSString::from_str("org.nspasteboard.ConcealedType"),
        );
        assert!(b.poll(&s)?.unwrap().marked);
        put(&b);
        b.pb.setString_forType(
            &NSString::from_str("com.example.editor"),
            &NSString::from_str("org.nspasteboard.source"),
        );
        b.pb.setString_forType(
            &NSString::from_str("https://demo.test/a?token=s"),
            &NSString::from_str("org.chromium.source-url"),
        );
        let capture = b.poll(&s)?.unwrap();
        assert_eq!(capture.source.label(), "com.example.editor · demo.test");
        put(&b);
        b.pb.setString_forType(
            &NSString::from_str("com.example.editor"),
            &NSString::from_str("org.nspasteboard.source"),
        );
        assert!(
            b.poll(&Settings {
                excluded_apps: vec!["com.example.editor".into()],
                ..s.clone()
            })?
            .is_none()
        );
        put(&b);
        b.skip();
        assert_eq!(b.poll(&s)?, None);
        let png = crate::history::png(&image::DynamicImage::new_rgba8(20, 20))?;
        b.pb.clearContents();
        b.pb.setData_forType(
            Some(&NSData::with_bytes(&png)),
            &NSString::from_str("public.png"),
        );
        assert_eq!(b.poll(&s)?, Some(Clip::Image(png.clone()).into()));
        b.restore(Clip::Image(png))?;
        assert_eq!(b.poll(&s)?, None);
        b.restore(Clip::Text("retour".into()))?;
        assert_eq!(b.pb.stringForType(&text).unwrap().to_string(), "retour");
        assert_eq!(b.poll(&s)?, None);
        b.restore_secret("exemple")?;
        assert_eq!(b.pb.stringForType(&text).unwrap().to_string(), "exemple");
        assert!(
            b.pb.types()
                .unwrap()
                .containsObject(&NSString::from_str("org.nspasteboard.ConcealedType"))
        );
        assert_eq!(b.poll(&s)?, None);
        put(&b);
        b.pb.setString_forType(
            &NSString::from_str(""),
            &NSString::from_str("org.nspasteboard.TransientType"),
        );
        assert_eq!(b.poll(&s)?, None);
        Ok(())
    }
}
