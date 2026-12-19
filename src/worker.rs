use crate::{
    Event,
    history::{Clip, History, Settings, png},
    platform::{self, Board},
};
use anyhow::Result;
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};
use winit::event_loop::EventLoopProxy;

pub enum Command {
    Captured(Clip),
    Configure(Settings),
    Authorized(u64, crate::auth::Grant),
    Restore(i64),
    Copy(i64),
    Save(i64),
    Preview(i64),
    Pin(i64),
    Remove(Option<i64>),
    Stop,
}

pub fn start(
    path: Option<PathBuf>,
    s: Settings,
    proxy: EventLoopProxy<Event>,
) -> (Sender<Command>, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let task = thread::spawn(move || {
        if run(path, s, &rx, &proxy).is_err() {
            let _ = proxy.send_event(Event::Warning(
                "Historique indisponible. Relance CyberCopy.".into(),
            ));
        }
    });
    (tx, task)
}

fn run(
    path: Option<PathBuf>,
    mut s: Settings,
    rx: &Receiver<Command>,
    proxy: &EventLoopProxy<Event>,
) -> Result<()> {
    let send = |e| {
        let _ = proxy.send_event(e);
    };
    let mut board = Board::new(path.is_none())?;
    let mut db = if let Some(dir) = path {
        platform::open_history(&dir).unwrap_or_else(|_| {
            send(Event::MemoryOnly);
            send(Event::Warning(
                "Base ou Trousseau inaccessible. Historique en mémoire uniquement.".into(),
            ));
            History::memory().expect("SQLite en mémoire")
        })
    } else {
        let mut h = History::memory()?;
        demo(&mut h)?;
        h
    };
    db.prune(&s)?;
    db.protect_existing(&s)?;
    let mut entries = db.list()?;
    send(Event::Rows(entries.clone()));
    let mut cleanup = Instant::now();
    loop {
        let wait = if s.recording() {
            Duration::from_millis(if cfg!(target_os = "macos") { 180 } else { 650 })
        } else {
            Duration::from_secs(60)
        };
        let cmd = rx.recv_timeout(wait);
        let mut changed = false;
        match cmd {
            Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::Configure(new)) => {
                if s.recording() != new.recording() {
                    board.skip();
                }
                if new.recognize_secrets && !s.recognize_secrets {
                    db.protect_existing(&new)?;
                    entries.clear();
                    changed = true;
                }
                s = new;
                changed |= db.prune(&s)? > 0;
            }
            Ok(Command::Authorized(serial, grant)) => {
                let text = if s.show_masked {
                    db.unlock(&grant).ok()
                } else {
                    None
                };
                match grant.purpose() {
                    crate::auth::Purpose::View => send(Event::Revealed(serial, grant.id(), text)),
                    crate::auth::Purpose::Paste => send(Event::Restored(
                        text.and_then(|t| board.restore_secret(&t).ok()),
                    )),
                }
            }
            Ok(Command::Pin(id)) => {
                db.pin(id)?;
                changed = true;
            }
            Ok(Command::Remove(id)) => {
                db.remove(id)?;
                changed = true;
            }
            Ok(Command::Captured(clip)) => {
                let warning = if board.publish(&clip).is_err() {
                    Some("Impossible d’écrire dans le presse-papiers.".to_string())
                } else if s.paused
                    || (if matches!(clip, Clip::Text(_)) {
                        !s.texts
                    } else {
                        !s.images
                    })
                {
                    Some("Capture copiée. L’enregistrement de ce format est suspendu.".into())
                } else {
                    let capture = crate::privacy::Capture {
                        clip,
                        marked: false,
                        source: crate::privacy::Source {
                            app: "CyberCopy".into(),
                            bundle: "app.cybercopy.desktop".into(),
                            ..Default::default()
                        },
                    };
                    if capture.source.excluded(&s) {
                        Some(
                            "Capture copiée. CyberCopy figure dans les applications exclues."
                                .into(),
                        )
                    } else if db.capture(capture, &s).is_err() {
                        Some("Capture copiée, mais l’historique est indisponible.".into())
                    } else {
                        entries = db.refresh(&entries)?;
                        send(Event::Rows(entries.clone()));
                        None
                    }
                };
                send(Event::Screen(crate::screen::Message::Published(warning)));
            }
            Ok(Command::Preview(id)) => {
                let clip = db.get(id);
                if let Ok(Clip::Motion { format, bytes, .. }) = clip {
                    let proxy = proxy.clone();
                    std::thread::spawn(move || {
                        let open = || -> Result<()> {
                            let file = crate::screen::export(format, &bytes)?;
                            drop(bytes);
                            play(file)
                        };
                        if open().is_err() {
                            let _ = proxy.send_event(Event::Warning(
                                "Lecture impossible avec le lecteur du système.".into(),
                            ));
                        }
                    });
                    continue;
                }
                let image = clip.and_then(preview_image).ok();
                send(Event::Preview(id, image));
            }
            Ok(Command::Copy(id)) => {
                let result = db.get(id).and_then(|clip| board.restore(clip));
                send(Event::ImageAction(
                    id,
                    if result.is_ok() {
                        "Image copiée"
                    } else {
                        "Copie impossible"
                    },
                ));
            }
            Ok(Command::Save(id)) => {
                let result = db.get(id).and_then(save_image);
                send(Event::ImageAction(
                    id,
                    if result.is_ok() {
                        "PNG dans Téléchargements"
                    } else {
                        "Enregistrement impossible"
                    },
                ));
            }
            Ok(Command::Restore(id)) => {
                let result = db.get(id).and_then(|clip| board.restore(clip));
                send(Event::Restored(result.ok()));
            }
            Err(RecvTimeoutError::Timeout) if s.recording() => match board.poll(&s) {
                Ok(Some(clip)) => match db.capture(clip, &s) {
                    Ok(()) => changed = true,
                    Err(_) => send(Event::Warning(
                        "Copie ignorée. Vérifie le format, la taille et l’espace libre.".into(),
                    )),
                },
                Ok(None) => {}
                Err(e) => send(Event::Warning(e.to_string())),
            },
            _ => {}
        }
        if cleanup.elapsed() >= Duration::from_secs(60) {
            board.expire_export();
            changed |= db.prune(&s)? > 0;
            cleanup = Instant::now();
        }
        if changed {
            entries = db.refresh(&entries)?;
            send(Event::Rows(entries.clone()));
        }
    }
    Ok(())
}

/// Quick Look on macOS. Elsewhere the default player opens a temporary copy,
/// removed a few minutes later.
fn play(file: tempfile::NamedTempFile) -> Result<()> {
    use std::process::{Command, Stdio};
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/qlmanage");
        c.arg("-p").arg(file.path());
        c
    };
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = Command::new("explorer.exe");
        c.arg(file.path());
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(file.path());
        c
    };
    let status = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status()?;
    // explorer.exe returns 1 even when it opened the file.
    anyhow::ensure!(status.success() || cfg!(windows), "Lecteur indisponible");
    if !cfg!(target_os = "macos") {
        // The player reads the file after the launcher returns.
        std::thread::sleep(Duration::from_secs(300));
    }
    drop(file);
    Ok(())
}

// Decode off the UI thread. Bound the texture independently of the stored original.
pub fn preview_image(clip: Clip) -> Result<egui::ColorImage> {
    let Clip::Image(bytes) = clip else {
        anyhow::bail!("Image attendue")
    };
    let img = crate::history::decode(&bytes)?;
    let pixels = if img.width().max(img.height()) > 2048 {
        img.thumbnail(2048, 2048).into_rgba8()
    } else {
        img.into_rgba8()
    };
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    ))
}

fn demo(h: &mut History) -> Result<()> {
    let s = Settings::default();
    for (clip, app, site) in [
        (Clip::Text("cargo build --release".into()), "Terminal", None),
        (
            Clip::Text("https://www.rust-lang.org/".into()),
            "Safari",
            None,
        ),
        (
            Clip::Text("Réunion à 14 h 30 • Salle Atlas".into()),
            "Notes",
            None,
        ),
        (
            Clip::Text("storePassword = exemple".into()),
            "Éditeur",
            None,
        ),
        (demo_image()?, "Chrome", Some("design.example")),
        (
            Clip::Text("Palette du projet · #6554E8".into()),
            "Figma",
            None,
        ),
    ] {
        h.capture(
            crate::privacy::Capture {
                clip,
                source: crate::privacy::Source {
                    app: app.into(),
                    site: site.map(String::from),
                    estimated: true,
                    ..Default::default()
                },
                marked: false,
            },
            &s,
        )?;
    }
    h.pin(h.list()?[0].id)?;
    Ok(())
}

pub fn demo_image() -> Result<Clip> {
    let img = image::RgbaImage::from_fn(640, 420, |x, y| {
        let color = if y as f32 > 300. + (x as f32 / 72.).sin() * 65. {
            [15, 55, 80, 255]
        } else if y as f32 > 255. + (x as f32 / 90.).cos() * 75. {
            [45, 114, 135, 255]
        } else if (x as i32 - 400).pow(2) + (y as i32 - 115).pow(2) < 60 * 60 {
            [255, 226, 167, 255]
        } else {
            [246, 146 + (y / 4) as u8, 136, 255]
        };
        image::Rgba(color)
    });
    Ok(Clip::Image(png(&img.into())?))
}

fn save_image(clip: Clip) -> Result<()> {
    use std::io::Write;
    let Clip::Image(bytes) = clip else {
        anyhow::bail!("PNG attendu")
    };
    let dir = dirs::download_dir().ok_or_else(|| anyhow::anyhow!("Téléchargements introuvable"))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    let path = dir.join(format!("CyberCopy-{stamp}.png"));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&path)?;
    if let Err(err) = file.write_all(&bytes) {
        let _ = std::fs::remove_file(path);
        return Err(err.into());
    }
    Ok(())
}
