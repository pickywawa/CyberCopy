#![cfg_attr(target_os = "linux", allow(dead_code, unused_imports))]
#[cfg(target_os = "macos")]
use anyhow::anyhow;
use anyhow::{Result, ensure};
use egui::*;
#[cfg(target_os = "macos")]
use objc2::AnyThread;
#[cfg(target_os = "macos")]
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
#[cfg(target_os = "macos")]
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};
use std::sync::mpsc::{self, Receiver};

/// Text recognition exists on this system: Vision on macOS, Windows.Media.Ocr on Windows.
pub const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "windows"));

/// A recognized run of text, in image coordinates from the top left (0..1).
#[derive(Clone, Debug)]
struct Piece {
    text: String,
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
}

/// Gives Vision room around the text and enough pixels per glyph: small
/// selections and non-Retina screens are enlarged.
fn prepare(image: &image::RgbaImage) -> image::RgbaImage {
    use image::imageops::{FilterType, overlay, resize};
    let (w, h) = image.dimensions();
    let longest = w.max(h).max(1);
    let factor = if longest < 1200 {
        (2400 / longest).clamp(1, 3)
    } else {
        1
    };
    let scaled = if factor > 1 {
        resize(image, w * factor, h * factor, FilterType::CatmullRom)
    } else {
        image.clone()
    };
    let pad = 24;
    let corners =
        [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)].map(|(x, y)| *image.get_pixel(x, y));
    let mut fill = [0u32; 4];
    for c in corners {
        for i in 0..4 {
            fill[i] += u32::from(c[i]);
        }
    }
    let fill = image::Rgba(fill.map(|v| (v / 4) as u8));
    let mut out =
        image::RgbaImage::from_pixel(scaled.width() + pad * 2, scaled.height() + pad * 2, fill);
    overlay(&mut out, &scaled, i64::from(pad), i64::from(pad));
    out
}

#[cfg(target_os = "macos")]
fn recognize(image: &image::RgbaImage) -> Result<String> {
    ensure!(image.width() > 0 && image.height() > 0, "Sélection vide");
    let bytes = crate::history::png(&prepare(image).into())?;
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(objc2_vision::VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    if objc2::available!(macos = 13.0) {
        request.setAutomaticallyDetectsLanguage(true);
    }
    request.setRecognitionLanguages(&NSArray::from_retained_slice(
        &["fr-FR", "en-US", "de-DE", "es-ES", "it-IT", "pt-BR"].map(NSString::from_str),
    ));
    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &NSData::with_bytes(&bytes),
        &NSDictionary::new(),
    );
    handler
        .performRequests_error(&NSArray::<VNRequest>::from_slice(&[&request]))
        .map_err(|_| anyhow!("Lecture impossible"))?;
    let pieces = request
        .results()
        .ok_or_else(|| anyhow!("Aucun résultat"))?
        .iter()
        .filter_map(|line| {
            let text = line.topCandidates(1).iter().next()?.string().to_string();
            // Vision measures from the bottom left.
            let b = unsafe { line.boundingBox() };
            Some(Piece {
                text,
                left: b.origin.x,
                right: b.origin.x + b.size.width,
                top: 1. - b.origin.y - b.size.height,
                bottom: 1. - b.origin.y,
            })
        })
        .collect();
    let text = layout(pieces);
    ensure!(!text.trim().is_empty(), "Aucun texte détecté");
    Ok(text)
}

/// Windows.Media.Ocr with the languages of the user profile.
#[cfg(target_os = "windows")]
fn recognize(image: &image::RgbaImage) -> Result<String> {
    use windows::{
        Graphics::Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize},
    };
    ensure!(image.width() > 0 && image.height() > 0, "Sélection vide");
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let mut img = prepare(image);
    let max = OcrEngine::MaxImageDimension()?.max(1);
    if img.width().max(img.height()) > max {
        let f = f64::from(max) / f64::from(img.width().max(img.height()));
        let (w, h) = (
            ((f64::from(img.width()) * f) as u32).max(1),
            ((f64::from(img.height()) * f) as u32).max(1),
        );
        img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    }
    let (w, h) = img.dimensions();
    let mut bgra = img.into_raw();
    for px in bgra.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let writer = DataWriter::new()?;
    writer.WriteBytes(&bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &writer.DetachBuffer()?,
        BitmapPixelFormat::Bgra8,
        w as i32,
        h as i32,
        BitmapAlphaMode::Premultiplied,
    )?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| anyhow::anyhow!("Aucune langue OCR installée"))?;
    let result = engine.RecognizeAsync(&bitmap)?.get()?;
    let (fw, fh) = (f64::from(w), f64::from(h));
    let mut pieces = vec![];
    for line in result.Lines()? {
        let mut b: Option<(f64, f64, f64, f64)> = None;
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            let (l, t) = (f64::from(r.X), f64::from(r.Y));
            let (rr, bb) = (l + f64::from(r.Width), t + f64::from(r.Height));
            b = Some(b.map_or((l, t, rr, bb), |(a, c, d, e)| {
                (a.min(l), c.min(t), d.max(rr), e.max(bb))
            }));
        }
        if let Some((l, t, r, bottom)) = b {
            pieces.push(Piece {
                text: line.Text()?.to_string(),
                left: l / fw,
                right: r / fw,
                top: t / fh,
                bottom: bottom / fh,
            });
        }
    }
    let text = layout(pieces);
    ensure!(!text.trim().is_empty(), "Aucun texte détecté");
    Ok(text)
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn recognize(_: &image::RgbaImage) -> Result<String> {
    anyhow::bail!("Reconnaissance de texte indisponible sur ce système")
}

/// Puts pieces back in reading order: rows top to bottom, then left to right.
/// Wide gaps in a row become tabs, wide gaps between rows blank lines.
fn layout(mut pieces: Vec<Piece>) -> String {
    pieces.retain(|p| !p.text.trim().is_empty());
    pieces.sort_by(|a, b| (a.top + a.bottom).total_cmp(&(b.top + b.bottom)));
    let mut rows: Vec<Vec<Piece>> = vec![];
    for piece in pieces {
        let center = (piece.top + piece.bottom) / 2.;
        let row = rows.iter_mut().rev().take(2).find(|row| {
            let top = row.iter().map(|p| p.top).fold(f64::MAX, f64::min);
            let bottom = row.iter().map(|p| p.bottom).fold(f64::MIN, f64::max);
            (top..bottom).contains(&center)
        });
        match row {
            Some(row) => row.push(piece),
            None => rows.push(vec![piece]),
        }
    }
    let mut out = String::new();
    let mut previous: Option<(f64, f64)> = None;
    for mut row in rows {
        row.sort_by(|a, b| a.left.total_cmp(&b.left));
        let top = row.iter().map(|p| p.top).fold(f64::MAX, f64::min);
        let bottom = row.iter().map(|p| p.bottom).fold(f64::MIN, f64::max);
        if let Some((prev_bottom, height)) = previous {
            out.push('\n');
            if top - prev_bottom > height * 0.9 {
                out.push('\n');
            }
        }
        for (i, p) in row.iter().enumerate() {
            if i > 0 {
                let prev = &row[i - 1];
                let glyph = (prev.right - prev.left) / prev.text.chars().count().max(1) as f64;
                out.push(if p.left - prev.right > glyph * 3. {
                    '\t'
                } else {
                    ' '
                });
            }
            out.push_str(p.text.trim());
        }
        previous = Some((bottom, bottom - top));
    }
    out
}

pub struct Reading {
    pub region: Rect,
    rx: Receiver<Result<String>>,
    result: Option<Result<String>>,
    pub all: bool,
    pub copy: Option<String>,
    selected: String,
    id: Id,
}
impl Reading {
    pub fn start(region: Rect, image: image::RgbaImage) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = super::pool(|| recognize(&image));
            let _ = tx.send(result);
        });
        Self {
            region,
            rx,
            result: None,
            all: false,
            copy: None,
            selected: String::new(),
            id: Id::new(std::time::Instant::now()),
        }
    }
    pub fn show(&mut self, ui: &mut Ui, panel: Rect) -> bool {
        if self.result.is_none() {
            self.result = self.rx.try_recv().ok();
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let mut copy = ui.input_mut(|i| {
            let mut yes = false;
            i.events.retain(|e| {
                if matches!(e, Event::Copy | Event::Cut) {
                    yes = true;
                    false
                } else {
                    true
                }
            });
            yes
        });
        super::editor::panel(ui.painter(), panel);
        ui.scope_builder(UiBuilder::new().max_rect(panel.shrink(12.)), |ui| {
            let text = match &self.result {
                Some(Ok(s)) => s,
                Some(Err(_)) => {
                    ui.label("Aucun texte lisible. Modifie le cadre.");
                    return;
                }
                None => {
                    ui.spinner();
                    ui.label("Lecture locale…");
                    return;
                }
            };
            ui.horizontal(|ui| {
                ui.strong("Texte reconnu");
                if ui
                    .add_enabled(
                        !self.selected.is_empty(),
                        Button::new("Copier la sélection"),
                    )
                    .clicked()
                {
                    copy = true;
                }
                if ui.button("Tout copier · Entrée").clicked() {
                    self.all = true;
                }
            });
            ui.separator();
            ScrollArea::vertical()
                .id_salt(self.id)
                .max_height(panel.height() - 64.)
                .show(ui, |ui| {
                    let mut value = text.as_str();
                    let out = TextEdit::multiline(&mut value)
                        .id(self.id)
                        .desired_width(f32::INFINITY)
                        .font(TextStyle::Body)
                        .show(ui);
                    if let Some(range) = out.cursor_range {
                        self.selected = range.slice_str(text).to_owned();
                    }
                });
            if self.all {
                self.copy = Some(text.clone());
            } else if copy && !self.selected.is_empty() {
                self.copy = Some(self.selected.clone());
            }
        });
        self.copy.is_some()
    }
}
#[cfg(target_os = "macos")]
pub(super) fn reads_synthetic_text() -> Result<()> {
    use super::ink::*;
    let mut img = image::RgbaImage::from_pixel(600, 150, image::Rgba([255; 4]));
    Layer::new(
        &[Mark {
            tool: Tool::Text,
            points: vec![pos2(45., 40.)],
            color: Color32::BLACK,
            width: 18.,
            text: "CyberCopy 2026".into(),
            variant: 0,
        }],
        Rect::from_min_size(Pos2::ZERO, vec2(600., 150.)),
        [600, 150],
    )
    .apply(&mut img);
    let text = objc2::rc::autoreleasepool(|_| recognize(&img))?;
    ensure!(text.contains("2026"), "Échec du test OCR");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str, left: f64, top: f64) -> Piece {
        Piece {
            text: text.into(),
            left,
            right: left + 0.02 * text.len() as f64,
            top,
            bottom: top + 0.04,
        }
    }

    #[test]
    fn layout_keeps_reading_order() {
        let text = layout(vec![
            piece("monde", 0.2, 0.101),
            piece("Prix", 0.7, 0.3),
            piece("Bonjour", 0.05, 0.1),
            piece("Café", 0.05, 0.3),
            piece("suite", 0.05, 0.15),
        ]);
        assert_eq!(text, "Bonjour monde\nsuite\n\nCafé\tPrix");
    }
    #[test]
    fn copy_selection_or_all() {
        let ctx = Context::default();
        let mut reading = Reading {
            region: Rect::EVERYTHING,
            rx: mpsc::channel().1,
            result: Some(Ok("Paris Montréal".into())),
            all: false,
            copy: None,
            selected: "Paris".into(),
            id: Id::new("fixture"),
        };
        for all in [false, true] {
            reading.all = all;
            let input = RawInput {
                events: vec![Event::Copy],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    reading.show(ui, Rect::from_min_size(Pos2::ZERO, vec2(700., 210.)));
                });
            });
            assert_eq!(
                reading.copy.take().as_deref(),
                Some(if all { "Paris Montréal" } else { "Paris" })
            );
        }
    }
}
