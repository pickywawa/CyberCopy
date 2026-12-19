//! Windows and Linux adapters. No persistent plaintext fallback.
use crate::history::{Clip, History, Settings, decode, png};
use anyhow::{Context, Result, bail};
use arboard::Clipboard;
use image::{DynamicImage, RgbaImage};
use sha2::{Digest, Sha256};
use std::path::Path;
use winit::{dpi::PhysicalPosition, window::Window};

const SERVICE: &str = "app.cybercopy.history";

/// SQLCipher database whose random key lives in the system secret store:
/// Credential Manager on Windows, Secret Service (GNOME Keyring, KWallet) on Linux.
pub fn open_history(dir: &Path) -> Result<History> {
    let path = dir.join("history.db");
    let entry = keyring::Entry::new(SERVICE, "local")?;
    let key = match entry.get_secret() {
        Ok(key) => key,
        Err(keyring::Error::NoEntry) if !path.exists() => {
            let mut key = vec![0; 32];
            getrandom::fill(&mut key)
                .map_err(|_| anyhow::anyhow!("Génération de clé impossible"))?;
            entry.set_secret(&key)?;
            // Read back: some stores accept writes they cannot return.
            anyhow::ensure!(entry.get_secret()? == key, "Coffre de secrets incohérent");
            key
        }
        Err(e) => return Err(e.into()),
    };
    History::encrypted(&path, &key)
}

fn launcher() -> Result<auto_launch::AutoLaunch> {
    // Inside an AppImage the executable is a temporary mount: register the image itself.
    let exe = std::env::var_os("APPIMAGE")
        .map(std::path::PathBuf::from)
        .map_or_else(std::env::current_exe, Ok)?;
    Ok(auto_launch::AutoLaunchBuilder::new()
        .set_app_name("CyberCopy")
        .set_app_path(exe.to_str().context("Chemin de l’application illisible")?)
        .build()?)
}
pub fn login() -> Option<bool> {
    if cfg!(debug_assertions) {
        return None;
    }
    launcher().ok()?.is_enabled().ok()
}
pub fn set_login(on: bool) -> Result<()> {
    let launcher = launcher()?;
    if on {
        launcher.enable()?;
    } else if launcher.is_enabled().unwrap_or(false) {
        launcher.disable()?;
    }
    if launcher.is_enabled()? != on {
        bail!("Le lancement à la connexion n’a pas pu être modifié");
    }
    Ok(())
}
pub fn open_privacy(_: crate::ui::Permission) {}
pub fn relaunch() -> bool {
    false
}
/// Next to the tray icon when the system reports where it is (Windows, some Linux panels),
/// otherwise centred on the active screen.
pub type Origin = PhysicalPosition<i32>;

/// Where the popup is, to reopen it there after a screen capture.
pub fn top_left(window: &Window) -> Origin {
    window.outer_position().unwrap_or_default()
}

pub fn show(window: &Window, near: Option<tray_icon::Rect>, at: Option<Origin>) {
    let size = window.outer_size();
    let monitor = window
        .current_monitor()
        .or_else(|| window.primary_monitor());
    let position = match (near, &monitor) {
        _ if at.is_some() => at,
        (Some(icon), Some(m)) => {
            let (mx, my) = (m.position().x, m.position().y);
            let (mw, mh) = (m.size().width as i32, m.size().height as i32);
            let (w, h) = (size.width as i32, size.height as i32);
            let (ix, iy) = (icon.position.x as i32, icon.position.y as i32);
            let x = (ix + icon.size.width as i32 / 2 - w / 2).clamp(mx + 8, mx + mw - w - 8);
            // Taskbar at the bottom: open above the icon, else below it.
            let y = if iy > my + mh / 2 {
                iy - h - 8
            } else {
                iy + icon.size.height as i32 + 8
            };
            Some(PhysicalPosition::new(x, y.clamp(my, my + mh - h)))
        }
        (None, Some(m)) => Some(PhysicalPosition::new(
            m.position().x + m.size().width.saturating_sub(size.width) as i32 / 2,
            m.position().y + m.size().height.saturating_sub(size.height) as i32 / 2,
        )),
        _ => None,
    };
    if let Some(p) = position {
        window.set_outer_position(p);
    }
    window.set_visible(true);
    window.focus_window();
}
pub fn hide(window: &Window) {
    window.set_visible(false);
}

pub type Receipt = ();

pub struct Board {
    device: Option<Clipboard>,
    previous: Option<[u8; 32]>,
    /// GIF or MP4 offered as a file; kept until the next copy.
    exported: Option<tempfile::NamedTempFile>,
}
impl Board {
    pub fn new(private: bool) -> Result<Self> {
        Ok(Self {
            device: if private {
                None
            } else {
                Some(Clipboard::new()?)
            },
            previous: None,
            exported: None,
        })
    }
    pub fn expire_export(&mut self) {}
    pub fn skip(&mut self) {
        self.previous = None;
    }
    pub fn poll(&mut self, s: &Settings) -> Result<Option<crate::privacy::Capture>> {
        let Some(pb) = &mut self.device else {
            return Ok(None);
        };
        let (digest, clip) = if s.texts
            && let Ok(t) = pb.get_text()
        {
            (Sha256::digest(t.as_bytes()).into(), Clip::Text(t))
        } else if s.images
            && let Ok(i) = pb.get_image()
        {
            let hash = Sha256::digest(&i.bytes).into();
            if self.previous == Some(hash) {
                return Ok(None);
            }
            let Some(img) =
                RgbaImage::from_raw(i.width as u32, i.height as u32, i.bytes.into_owned())
            else {
                return Ok(None);
            };
            (hash, Clip::Image(png(&DynamicImage::ImageRgba8(img))?))
        } else {
            self.previous = Some([0; 32]);
            return Ok(None);
        };
        let old = self.previous.replace(digest);
        let fresh = old.filter(|d| *d != digest).map(|_| clip.into());
        if fresh.is_some() {
            self.exported = None;
        }
        Ok(fresh)
    }
    pub fn restore_secret(&mut self, text: &str) -> Result<Receipt> {
        self.exported = None;
        let pb = self
            .device
            .as_mut()
            .context("Presse-papiers indisponible")?;
        // Ask clipboard managers and Windows cloud history not to keep the secret.
        #[cfg(target_os = "windows")]
        {
            use arboard::SetExtWindows;
            pb.set()
                .exclude_from_history()
                .exclude_from_cloud()
                .text(text)?;
        }
        #[cfg(target_os = "linux")]
        {
            use arboard::SetExtLinux;
            pb.set().exclude_from_history().text(text)?;
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        pb.set_text(text)?;
        self.skip();
        Ok(())
    }
    pub fn restore(&mut self, c: Clip) -> Result<Receipt> {
        self.publish(&c)
    }
    pub fn publish(&mut self, c: &Clip) -> Result<Receipt> {
        if let Some(pb) = &mut self.device {
            match c {
                Clip::Text(t) => pb.set_text(t.clone())?,
                Clip::Image(bytes) => {
                    let img = decode(bytes)?.to_rgba8();
                    pb.set_image(arboard::ImageData {
                        width: img.width() as usize,
                        height: img.height() as usize,
                        bytes: img.into_raw().into(),
                    })?;
                }
                Clip::Motion { format, bytes, .. } => {
                    let file = crate::screen::export(*format, bytes)?;
                    pb.set().file_list(&[file.path()])?;
                    self.exported = Some(file);
                }
            }
        }
        self.skip();
        Ok(())
    }
}
