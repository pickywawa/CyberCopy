use anyhow::{Result, anyhow, ensure};
use egui::*;
use objc2::AnyThread;
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};
use std::sync::mpsc::{self, Receiver};

fn recognize(bytes: &[u8]) -> Result<String> {
    let request = VNRecognizeTextRequest::new();
    request.setRecognitionLevel(objc2_vision::VNRequestTextRecognitionLevel::Fast);
    request.setRecognitionLanguages(&NSArray::from_retained_slice(&[
        NSString::from_str("fr-FR"),
        NSString::from_str("en-US"),
    ]));
    let handler = VNImageRequestHandler::initWithData_options(
        VNImageRequestHandler::alloc(),
        &NSData::with_bytes(bytes),
        &NSDictionary::new(),
    );
    handler
        .performRequests_error(&NSArray::<VNRequest>::from_slice(&[&request]))
        .map_err(|_| anyhow!("Lecture impossible"))?;
    let lines = request
        .results()
        .ok_or_else(|| anyhow!("Aucun résultat"))?
        .iter()
        .filter_map(|line| {
            line.topCandidates(1)
                .iter()
                .next()
                .map(|t| t.string().to_string())
        })
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(!lines.trim().is_empty(), "Aucun texte détecté");
    Ok(lines)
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
            let result = objc2::rc::autoreleasepool(|_| {
                crate::history::png(&image.into()).and_then(|b| recognize(&b))
            });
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
    let text = objc2::rc::autoreleasepool(|_| recognize(&crate::history::png(&img.into())?))?;
    ensure!(text.contains("2026"), "Échec du test OCR");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
