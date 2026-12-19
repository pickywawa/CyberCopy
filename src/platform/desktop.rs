//! Experimental adapters for Windows and X11. No persistent plaintext fallback.
use crate::history::{Clip, History, Settings, decode, png};
use anyhow::{Result, bail};
use arboard::Clipboard;
use image::{DynamicImage, RgbaImage};
use sha2::{Digest, Sha256};
use std::path::Path;
use winit::{dpi::PhysicalPosition, window::Window};

pub fn open_history(_: &Path) -> Result<History> {
    History::memory()
}
pub fn applications() -> Vec<(String, String)> {
    vec![]
}
pub fn login() -> Option<bool> {
    None
}
pub fn set_login(_: bool) -> Result<()> {
    bail!("Démarrage à la connexion disponible sur Mac uniquement")
}
pub fn open_privacy(_: crate::ui::Permission) {}
pub fn relaunch() -> bool {
    false
}
pub fn show(window: &Window, _: bool) {
    if let Some(m) = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
    {
        let size = window.outer_size();
        let p = m.position();
        window.set_outer_position(PhysicalPosition::new(
            p.x + m.size().width.saturating_sub(size.width) as i32 / 2,
            p.y + m.size().height.saturating_sub(size.height) as i32 / 2,
        ));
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
        })
    }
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
        Ok(old.filter(|d| *d != digest).map(|_| clip.into()))
    }
    pub fn restore_secret(&mut self, _: &str) -> Result<Receipt> {
        bail!("Authentification indisponible")
    }
    pub fn restore(&mut self, c: Clip) -> Result<()> {
        if let Some(pb) = &mut self.device {
            match c {
                Clip::Text(t) => pb.set_text(t)?,
                Clip::Image(bytes) => {
                    let img = decode(&bytes)?.to_rgba8();
                    pb.set_image(arboard::ImageData {
                        width: img.width() as usize,
                        height: img.height() as usize,
                        bytes: img.into_raw().into(),
                    })?;
                }
            }
        }
        self.skip();
        Ok(())
    }
}
