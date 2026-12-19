use crate::history::Entry;
use crate::{
    ui::{Action, VIOLET, glyph, muted},
    worker::Command,
};
use egui::{
    Align, Color32, CursorIcon, FontId, Layout, Rect, RichText, Sense, TextureHandle, Ui, Vec2,
    pos2, vec2,
};
use egui_phosphor::regular as icon;

pub struct Preview {
    pub id: i64,
    pub texture: Option<TextureHandle>,
    title: String,
    meta: String,
    pub status: Option<&'static str>,
    zoom: f32,
    offset: Vec2,
}

impl Preview {
    pub fn new(entry: &Entry) -> Self {
        Self {
            id: entry.id,
            texture: None,
            title: entry.title.clone(),
            meta: format!("{} · {}", crate::ui::age(entry.date), entry.source),
            status: None,
            zoom: 1.,
            offset: Vec2::ZERO,
        }
    }

    fn set_zoom(&mut self, zoom: f32) {
        let next = zoom.clamp(1., 8.);
        self.offset *= next / self.zoom;
        self.zoom = next;
    }

    /// Returns true to go back to the same history and search results.
    pub fn draw(&mut self, ui: &mut Ui, action: &mut Option<Action>) -> bool {
        let mut back = false;
        ui.horizontal(|ui| {
            back = crate::ui::glyph(ui, icon::ARROW_LEFT, "Retour à l’historique (Échap)");
            ui.label(RichText::new("Aperçu").strong().size(19.));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glyph(ui, icon::X, "Masquer") {
                    *action = Some(Action::Hide);
                }
                ui.label(
                    RichText::new(&self.title)
                        .size(13.)
                        .color(crate::ui::muted(ui)),
                );
            });
        });
        ui.add_space(5.);
        let size = vec2(ui.available_width(), (ui.available_height() - 82.).max(40.));
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let background = if ui.visuals().dark_mode {
            Color32::from_rgb(15, 16, 24)
        } else {
            Color32::from_rgb(235, 236, 244)
        };
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 10., background);
        if response.double_clicked() {
            self.set_zoom(if self.zoom > 1. { 1. } else { 2. });
        }
        if response.hovered() {
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta.y * 0.006).exp());
            self.set_zoom(self.zoom * factor);
        }
        if let Some(texture) = &self.texture {
            let original = texture.size_vec2();
            let fit = rect.shrink(8.).size() / original;
            let scaled = original * fit.x.min(fit.y).min(1.) * self.zoom;
            let limit = ((scaled - rect.size()) * 0.5).max(Vec2::ZERO);
            self.offset = (self.offset + response.drag_delta()).clamp(-limit, limit);
            response.on_hover_cursor(if limit == Vec2::ZERO {
                CursorIcon::ZoomIn
            } else {
                CursorIcon::Grab
            });
            painter.image(
                texture.id(),
                Rect::from_center_size(rect.center() + self.offset, scaled),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Chargement…",
                FontId::proportional(14.),
                crate::ui::muted(ui),
            );
        }
        ui.horizontal(|ui| {
            ui.add_sized(
                [210., 20.],
                egui::Label::new(RichText::new(&self.meta).size(12.).color(muted(ui))).truncate(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = if self.zoom > 1. {
                    "Glisser pour déplacer"
                } else {
                    "Double-clic pour zoomer"
                };
                ui.label(
                    RichText::new(self.status.unwrap_or(tip))
                        .size(12.)
                        .color(muted(ui)),
                );
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if crate::ui::glyph(ui, icon::MAGNIFYING_GLASS_MINUS, "Réduire") {
                self.set_zoom(self.zoom / 1.5);
            }
            ui.add_sized(
                [48., 28.],
                egui::Label::new(format!("{:.0} %", self.zoom * 100.)),
            );
            if crate::ui::glyph(ui, icon::MAGNIFYING_GLASS_PLUS, "Agrandir") {
                self.set_zoom(self.zoom * 1.5);
            }
            if crate::ui::glyph(ui, icon::ARROWS_IN, "Ajuster à la fenêtre") {
                self.set_zoom(1.);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let copy = egui::Button::new(
                    RichText::new(format!("Copier  {}", icon::ARROW_ELBOW_DOWN_LEFT))
                        .color(Color32::WHITE),
                )
                .fill(VIOLET);
                if ui.add_sized([98., 30.], copy).clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    *action = Some(Action::Send(Command::Copy(self.id)));
                }
                if glyph(
                    ui,
                    icon::DOWNLOAD_SIMPLE,
                    "Enregistrer le PNG dans Téléchargements",
                ) {
                    *action = Some(Action::Send(Command::Save(self.id)));
                }
            });
        });
        back
    }
}
