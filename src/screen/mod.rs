#[cfg(target_os = "macos")]
mod native;
#[cfg(not(target_os = "macos"))]
#[path = "native_desktop.rs"]
mod native;
mod ocr;
#[cfg(target_os = "macos")]
mod video;
#[cfg(not(target_os = "macos"))]
#[path = "video_desktop.rs"]
mod video;
use crate::history::Format;
use anyhow::Result;

pub fn export(format: Format, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    use std::io::Write;
    let suffix = match format {
        Format::Gif => ".gif",
        Format::Mp4 => ".mp4",
        _ => anyhow::bail!("Format inconnu"),
    };
    let mut file = tempfile::Builder::new()
        .prefix("CyberCopy-")
        .suffix(suffix)
        .tempfile()?;
    file.write_all(bytes)?;
    file.flush()?;
    Ok(file)
}
/// Runs `job` in an autorelease pool where the system needs one.
pub(crate) fn pool<T>(job: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    return objc2::rc::autoreleasepool(|_| job());
    #[cfg(not(target_os = "macos"))]
    job()
}

mod editor;
mod ink;
mod record;
mod shapes;

use crate::{
    CyberCopy, Event,
    history::{Clip, MAX_IMAGE, png},
    worker::Command,
};
use anyhow::{Context, anyhow, ensure};
use editor::{Editor, Frozen};
use egui::{Color32, RichText};
use native::{Display, Frames};
use std::{
    sync::mpsc::{self, Sender},
    time::{Duration, Instant},
};

#[derive(Default)]
pub enum Session {
    #[default]
    Idle,
    Loading(u64),
    Edit(Display, Box<Editor>, Others),
    Recording {
        start: Instant,
        stop: Sender<bool>,
    },
    Finishing,
}
/// The other displays, frozen at the same moment and darkened meanwhile.
pub struct Others {
    shots: Vec<(Display, Frozen)>,
    _dim: native::Dim,
}
pub enum Message {
    Begin,
    Ready(u64, Display, Result<Frozen>, Vec<(Display, Frozen)>),
    Produced(Result<Option<Clip>>),
    Published(Option<String>),
}
/// Ctrl + Shift + Cmd + S on macOS, Ctrl + Alt + Shift + S elsewhere.
pub fn shortcut() -> global_hotkey::hotkey::HotKey {
    use global_hotkey::hotkey::*;
    let third = if cfg!(target_os = "macos") {
        Modifiers::SUPER
    } else {
        Modifiers::ALT
    };
    HotKey::new(
        Some(Modifiers::CONTROL | Modifiers::SHIFT | third),
        Code::KeyS,
    )
}
pub fn shortcut_keys() -> [&'static str; 4] {
    if cfg!(target_os = "macos") {
        ["Ctrl", "Maj", "Cmd", "S"]
    } else {
        ["Ctrl", "Alt", "Maj", "S"]
    }
}
impl Session {
    pub fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

fn freeze(display: Display, demo: bool) -> Result<Frozen> {
    if demo {
        let Clip::Image(bytes) = crate::worker::demo_image()? else {
            unreachable!()
        };
        let area = display.bounds();
        let [w, h] = display.pixels();
        let img = crate::history::decode(&bytes)?.resize_exact(
            w,
            h,
            image::imageops::FilterType::Triangle,
        );
        return Ok(Frozen::new(
            img.into_rgba8(),
            vec![area.shrink2(area.size() * 0.2)],
        ));
    }
    let frames = Frames::start(display, display.bounds(), display.pixels(), 10, false)?;
    let image = frames
        .rx
        .recv_timeout(Duration::from_secs(5))
        .context("Aucune image reçue. Vérifie l’accès à l’écran.")?;
    let windows = frames.windows.clone();
    drop(frames);
    Ok(Frozen::new(image, windows))
}

fn still(display: Display, edit: Editor) -> Result<Option<Clip>> {
    let r = edit.region.context("Sélection absente")?;
    let img = edit.shot.image;
    let [x, y, w, h] = ink::crop(r, display.bounds(), [img.width(), img.height()]);
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 24_000_000,
        "Sélection trop grande pour l’historique (24 Mpx)."
    );
    let mut part = image::imageops::crop_imm(&img, x, y, w, h).to_image();
    drop(img);
    ink::Layer::new(&edit.marks, r, [w, h]).apply(&mut part);
    let bytes = png(&part.into())?;
    ensure!(
        bytes.len() <= MAX_IMAGE,
        "Image de plus de 32 Mio. Réduis la sélection."
    );
    Ok(Some(Clip::Image(bytes)))
}

fn controls(ctx: &egui::Context, start: Instant, mode: Format) -> Option<bool> {
    let mut result = None;
    ctx.request_repaint_after(Duration::from_millis(250));
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(Color32::from_rgb(30, 31, 44))
                .inner_margin(8),
        )
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                let s = start.elapsed().as_secs();
                ui.colored_label(
                    Color32::from_rgb(255, 66, 85),
                    egui_phosphor::regular::RECORD,
                );
                ui.label(
                    RichText::new(format!("{}  {:02}:{:02}", mode.label(), s / 60, s % 60))
                        .monospace()
                        .color(Color32::WHITE),
                );
                if ui
                    .add_sized(
                        [82., 32.],
                        egui::Button::new(RichText::new("Stop").color(Color32::WHITE))
                            .fill(Color32::from_rgb(206, 46, 74)),
                    )
                    .clicked()
                {
                    result = Some(true);
                }
                if ui.button("Annuler").clicked() {
                    result = Some(false);
                }
            });
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(false);
    }
    if ctx.input(|i| {
        i.events.iter().any(|e| {
            matches!(
                e,
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        })
    }) {
        return Some(true);
    }
    result
}

impl CyberCopy {
    fn begin_screen(&mut self) -> Result<()> {
        if self.screen.busy()
            || self.popup.authenticating
            || self.popup.is_revealing()
            || self.restoring != crate::RestoreState::Idle
        {
            return Ok(());
        }
        if !self.settings.enabled || self.worker.is_none() {
            if !self.visible {
                self.open(false)
            }
            return Ok(());
        }
        let demo = self.popup.demo;
        if !demo && !native::permission() {
            // Ask from the popup itself: no move, and no system prompt hidden
            // behind a window that stays on top.
            if self.popup.screen_permission == crate::ui::ScreenAccess::Granted {
                self.popup.screen_permission = crate::ui::ScreenAccess::Missing;
            }
            if !self.visible {
                self.open(false);
            }
            return Ok(());
        }
        let window = &self.renderer.as_ref().unwrap().window;
        let displays = Display::all(window);
        let display = Display::current(window)?;
        self.screen_origin = self.visible.then(|| crate::platform::top_left(window));
        self.hide();
        self.serial = self.serial.wrapping_add(1);
        let token = self.serial;
        self.screen = Session::Loading(token);
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            // Freeze every display at once: the pointer may move to another one.
            let (shot, others) = std::thread::scope(|scope| {
                let others: Vec<_> = displays
                    .into_iter()
                    .filter(|d| *d != display && !demo)
                    .map(|d| scope.spawn(move || pool(|| freeze(d, false)).map(|f| (d, f))))
                    .collect();
                let shot = pool(|| freeze(display, demo));
                let others = others
                    .into_iter()
                    .filter_map(|h| h.join().ok()?.ok())
                    .collect::<Vec<_>>();
                (shot, others)
            });
            let _ = proxy.send_event(Event::Screen(Message::Ready(token, display, shot, others)));
        });
        Ok(())
    }
    pub fn screen_event(&mut self, msg: Message) {
        if let Err(e) = self.handle_screen(msg) {
            self.finish_screen(Some(e.to_string()));
        }
    }
    fn handle_screen(&mut self, msg: Message) -> Result<()> {
        match msg {
            Message::Begin => {
                if matches!(self.screen, Session::Recording { .. }) {
                    self.stop_screen(true);
                } else {
                    self.begin_screen()?;
                }
            }
            Message::Ready(token, display, shot, shots) if matches!(self.screen, Session::Loading(id) if token==id) =>
            {
                let editor = Editor::new(shot?, self.settings.screen_mode);
                let all: Vec<_> = shots.iter().map(|(d, _)| *d).chain([display]).collect();
                let others = Others {
                    shots,
                    _dim: native::dim(&all, display),
                };
                self.screen = Session::Edit(display, Box::new(editor), others);
                self.visible = true;
                self.focused = false;
                display.present(&self.renderer.as_ref().unwrap().window, false);
            }
            Message::Produced(result) => {
                if self.visible {
                    self.leave_screen();
                }
                self.screen = Session::Finishing;
                if let Some(clip) = result? {
                    self.worker
                        .as_ref()
                        .context("Historique indisponible")?
                        .0
                        .send(Command::Captured(clip))
                        .map_err(|_| anyhow!("Historique indisponible"))?;
                } else {
                    self.screen = Session::Idle;
                }
            }
            Message::Published(error) => self.finish_screen(error),
            _ => {}
        }
        Ok(())
    }
    fn leave_screen(&mut self) {
        self.hide();
        let r = self.renderer.as_mut().unwrap();
        native::reset(&r.window);
        r.resize();
        r.draw(|ctx| {
            egui::CentralPanel::default().show(ctx, |_| {});
        });
    }
    fn finish_screen(&mut self, warning: Option<String>) {
        if self.visible && self.screen.busy() {
            self.leave_screen();
        }
        self.screen = Session::Idle;
        self.popup.warning = warning;
        if !self.visible {
            self.open(false);
        }
    }
    pub fn stop_screen(&mut self, keep: bool) {
        if let Session::Recording { stop, .. } = &self.screen {
            let _ = stop.send(keep);
            self.screen = Session::Finishing;
            self.leave_screen();
        } else if matches!(self.screen, Session::Edit(..) | Session::Loading(_)) {
            self.screen = Session::Idle;
            if self.visible {
                self.leave_screen();
            }
        }
    }
    pub fn draw_screen(&mut self) {
        let r = self.renderer.as_mut().unwrap();
        match &mut self.screen {
            Session::Recording { start, .. } => {
                let mut end = None;
                r.draw(|ctx| end = controls(ctx, *start, self.settings.screen_mode).or(end));
                if let Some(keep) = end {
                    self.stop_screen(keep);
                }
            }
            Session::Edit(display, edit, others) => {
                // Move the overlay to the display under the pointer while framing.
                if edit.selecting() {
                    let list: Vec<_> = others.shots.iter().map(|(d, _)| *d).collect();
                    if let Some(i) = Display::under_pointer(&list) {
                        let (next, shot) = others.shots.remove(i);
                        let previous = edit.replace_shot(shot);
                        others.shots.push((*display, previous));
                        *display = next;
                        let all: Vec<_> = list.iter().copied().chain([next]).collect();
                        others._dim = native::dim(&all, next);
                        next.present(&r.window, false);
                        r.resize();
                    }
                }
                let mut action = None;
                r.draw(|ctx| action = edit.draw(ctx).or(action));
                if edit.mode != self.settings.screen_mode {
                    self.settings.screen_mode = edit.mode;
                    self.save_settings();
                }
                match action {
                    Some(editor::Action::Cancel) => self.stop_screen(false),
                    Some(editor::Action::Submit) => self.submit_screen(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    fn submit_screen(&mut self) {
        let Session::Edit(display, mut edit, _) =
            std::mem::replace(&mut self.screen, Session::Finishing)
        else {
            return;
        };
        let proxy = self.proxy.clone();
        let mode = edit.mode;
        if mode == Format::Ocr {
            let text = edit.reading.take().and_then(|r| r.copy);
            drop(edit);
            self.leave_screen();
            self.screen_event(Message::Produced(Ok(text.map(Clip::Text))));
            return;
        }
        let job: Box<dyn FnOnce() -> Result<Option<Clip>> + Send> = if mode == Format::Png {
            // The worker needs only the source pixels, crop and paths.
            edit.release_textures();
            self.leave_screen();
            Box::new(move || still(display, *edit))
        } else {
            let rect = edit.region.unwrap();
            let marks = std::mem::take(&mut edit.marks);
            drop(edit);
            let (stop, rx) = mpsc::channel();
            self.screen = Session::Recording {
                start: Instant::now(),
                stop,
            };
            let r = self.renderer.as_mut().unwrap();
            display.present(&r.window, true);
            r.resize();
            r.draw(|ctx| {
                controls(ctx, Instant::now(), mode);
            });
            let demo = self.popup.demo;
            let limit = self.settings.disk_mb as usize * crate::history::MIB;
            Box::new(move || record::record(display, rect, marks, mode, rx, demo, limit))
        };
        std::thread::spawn(move || {
            let result = pool(job);
            let _ = proxy.send_event(Event::Screen(Message::Produced(result)));
        });
    }
}

// Only invoked by --demo --previews. Never starts a system capture.
pub fn previews(r: &mut crate::Renderer) -> Result<()> {
    let display = Display::current(&r.window)?;
    let mut edit = Editor::new(freeze(display, true)?, Format::Png);
    let initial = r.window.inner_size();
    for stage in ["selection", "capture", "recording"] {
        display.present(&r.window, stage == "recording");
        r.resize();
        if stage == "capture" {
            edit.demo_selection(display.bounds());
        }
        let size = r.window.inner_size();
        if stage != "recording" {
            ensure!(
                display.pixels() == [size.width, size.height],
                "Dimensions incorrectes {:?} / {:?}",
                display.pixels(),
                size
            );
        }
        let start = Instant::now();
        for _ in 0..3 {
            r.gui.run(&r.window, |ctx| {
                if stage == "recording" {
                    controls(ctx, start, Format::Mp4);
                } else {
                    edit.draw(ctx);
                    if stage == "selection" {
                        edit.demo_lens(ctx, display.bounds());
                    }
                }
            });
            r.gui.paint(&r.window);
        }
        let img = r.gui.painter.read_screen_rgba(size.into());
        let data: Vec<_> = img.pixels.into_iter().flat_map(|p| p.to_array()).collect();
        image::save_buffer(
            format!("target/previews/{stage}.png"),
            &data,
            size.width,
            size.height,
            image::ColorType::Rgba8,
        )?;
    }
    native::reset(&r.window);
    r.resize();
    ensure!(
        r.window.inner_size() == initial,
        "Taille de la fenêtre non restaurée"
    );
    Ok(())
}
#[cfg(target_os = "macos")]
pub use native::verify;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        history::{History, MAX_RECORDING, Settings},
        platform::Board,
    };

    #[test]
    fn still_crop_and_private_clipboard() -> Result<()> {
        let d = native::test_display();
        let mut edit = Editor::new(freeze(d, true)?, Format::Png);
        edit.region = Some(egui::Rect::from_min_size(
            egui::pos2(2., 2.),
            egui::vec2(60., 40.),
        ));
        let clip = still(d, edit)?.unwrap();
        let Clip::Image(bytes) = &clip else { panic!() };
        let decoded = crate::history::decode(bytes)?;
        assert_eq!((decoded.width(), decoded.height()), (120, 80));
        let mut b = Board::new(true)?;
        b.publish(&clip)?;
        assert!(b.poll(&Settings::default())?.is_none());
        Ok(())
    }

    #[test]
    fn recording_private_clipboard_and_encrypted_history() -> Result<()> {
        let d = native::test_display();
        let r = egui::Rect::from_min_size(egui::pos2(22., 28.), egui::vec2(160., 110.));
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("media.db");
        let s = Settings::default();
        let mut b = Board::new(true)?;
        for mode in [Format::Gif, Format::Mp4] {
            let (tx, rx) = mpsc::channel();
            let timer = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(650));
                let _ = tx.send(true);
            });
            let clip =
                pool(|| record::record(d, r, vec![], mode, rx, true, MAX_RECORDING))?.unwrap();
            timer.join().unwrap();
            b.publish(&clip)?;
            assert!(b.poll(&s)?.is_none());
            let mut h = History::encrypted(&path, &[21; 32])?;
            h.add(clip, &s)?;
            drop(h);
            let h = History::encrypted(&path, &[21; 32])?;
            let entry = h.list()?.remove(0);
            assert!(entry.thumb.is_some());
            assert_eq!(entry.format, mode);
            let Clip::Motion { format, bytes, .. } = h.get(entry.id)? else {
                panic!()
            };
            assert_eq!(format, mode);
            match mode {
                Format::Gif => assert_eq!(&bytes[..3], b"GIF"),
                Format::Mp4 => assert_eq!(&bytes[4..8], b"ftyp"),
                _ => unreachable!(),
            }
        }
        Ok(())
    }
}
