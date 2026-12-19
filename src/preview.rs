use crate::history::Entry;
use crate::{
    ui::{Action, Btn, button, footer, icon_button, pal},
    worker::Command,
};
use egui::{
    Align, Align2, Color32, CursorIcon, FontFamily, FontId, Layout, Rect, RichText, Sense, Shadow,
    Stroke, StrokeKind, TextureHandle, Ui, UiBuilder, Vec2, pos2, vec2,
};
use egui_phosphor::regular as icon;

const TOOLBAR: f32 = 59.;

pub struct Preview {
    pub id: i64,
    pub texture: Option<TextureHandle>,
    age: String,
    source: String,
    pub status: Option<&'static str>,
    zoom: f32,
    offset: Vec2,
}

impl Preview {
    pub fn new(entry: &Entry) -> Self {
        Self {
            id: entry.id,
            texture: None,
            age: crate::ui::age(entry.date),
            source: entry.source.clone(),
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
        let p = pal(ui);
        let full = ui.max_rect();
        let mut back = false;
        // Header.
        let header = Rect::from_min_size(full.min + vec2(10., 14.), vec2(full.width() - 24., 30.));
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(header)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                back = icon_button(
                    ui,
                    icon::ARROW_LEFT,
                    "Retour à la liste (Échap)",
                    p.text2,
                    17.,
                )
                .clicked();
                ui.label(RichText::new("Aperçu").strong().size(16.).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.;
                    if icon_button(ui, icon::X, "Masquer", p.muted, 16.).clicked() {
                        *action = Some(Action::Hide);
                    }
                    if let Some(texture) = &self.texture {
                        let [w, h] = texture.size();
                        let galley = ui.painter().layout_no_wrap(
                            format!("{w} × {h} px"),
                            FontId::monospace(11.),
                            p.text2,
                        );
                        let (r, _) =
                            ui.allocate_exact_size(galley.size() + vec2(16., 6.), Sense::hover());
                        ui.painter().rect(
                            r,
                            6.,
                            p.inset,
                            Stroke::new(1_f32, p.border),
                            StrokeKind::Inside,
                        );
                        ui.painter().galley(r.min + vec2(8., 3.), galley, p.text2);
                    }
                });
            },
        );
        // Stage with a dotted background.
        let stage = Rect::from_min_max(
            pos2(full.left() + 14., header.bottom() + 12.),
            pos2(full.right() - 14., full.bottom() - TOOLBAR - 30.),
        );
        let response = ui.interact(stage, ui.id().with("stage"), Sense::click_and_drag());
        let painter = ui.painter_at(stage);
        painter.rect_filled(stage, 10., p.inset);
        let mut y = stage.top() + 7.;
        while y < stage.bottom() {
            let mut x = stage.left() + 7.;
            while x < stage.right() {
                painter.circle_filled(pos2(x, y), 0.8, p.dots);
                x += 14.;
            }
            y += 14.;
        }
        if response.double_clicked() {
            self.set_zoom(if self.zoom > 1. { 1. } else { 2. });
        }
        if response.hovered() {
            let factor = ui.input(|i| i.zoom_delta() * (i.smooth_scroll_delta.y * 0.006).exp());
            self.set_zoom(self.zoom * factor);
        }
        if let Some(texture) = &self.texture {
            let original = texture.size_vec2();
            let fit = stage.shrink(16.).size() / original;
            let scaled = original * fit.x.min(fit.y).min(1.) * self.zoom;
            let limit = ((scaled - stage.size()) * 0.5 + vec2(16., 16.)).max(Vec2::ZERO);
            let limit = if self.zoom > 1. { limit } else { Vec2::ZERO };
            self.offset = (self.offset + response.drag_delta()).clamp(-limit, limit);
            response.on_hover_cursor(if limit == Vec2::ZERO {
                CursorIcon::ZoomIn
            } else {
                CursorIcon::Grab
            });
            let image = Rect::from_center_size(stage.center() + self.offset, scaled);
            painter.add(
                Shadow {
                    offset: [0, 10],
                    blur: 30,
                    spread: 0,
                    color: Color32::from_black_alpha(if p.dark { 128 } else { 46 }),
                }
                .as_shape(image, 4.),
            );
            egui::Image::from_texture((texture.id(), original))
                .corner_radius(4.)
                .paint_at(&ui.new_child(UiBuilder::new().max_rect(stage)), image);
        } else {
            painter.text(
                stage.center(),
                Align2::CENTER_CENTER,
                "Chargement…",
                FontId::proportional(13.),
                p.muted,
            );
        }
        ui.painter()
            .rect_stroke(stage, 10., Stroke::new(1_f32, p.line), StrokeKind::Inside);
        // Meta line.
        let meta = Rect::from_min_max(
            pos2(full.left() + 16., stage.bottom() + 10.),
            pos2(full.right() - 16., stage.bottom() + 24.),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(meta)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 6.;
                ui.label(
                    RichText::new(&self.age)
                        .family(FontFamily::Monospace)
                        .size(11.)
                        .color(p.text3),
                );
                ui.label(RichText::new("·").size(11.).color(p.muted));
                ui.add(
                    egui::Label::new(RichText::new(&self.source).size(11.).color(p.muted))
                        .truncate(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let tip = if self.zoom > 1. {
                        "Glisser pour déplacer"
                    } else {
                        "Double-clic pour zoomer"
                    };
                    ui.label(
                        RichText::new(self.status.unwrap_or(tip))
                            .size(11.)
                            .color(p.muted),
                    );
                });
            },
        );
        // Toolbar.
        footer(ui, TOOLBAR, |ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            let (group, _) = ui.allocate_exact_size(vec2(150., 38.), Sense::hover());
            ui.painter().rect(
                group,
                9.,
                p.inset,
                Stroke::new(1_f32, p.line),
                StrokeKind::Inside,
            );
            let mut g = ui.new_child(
                UiBuilder::new()
                    .max_rect(group.shrink(4.))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            g.spacing_mut().item_spacing.x = 2.;
            if icon_button(
                &mut g,
                icon::MAGNIFYING_GLASS_MINUS,
                "Dézoomer",
                p.text2,
                16.,
            )
            .clicked()
            {
                self.set_zoom(self.zoom / 1.5);
            }
            g.add_sized(
                [44., 30.],
                egui::Label::new(
                    RichText::new(format!("{:.0} %", self.zoom * 100.))
                        .family(FontFamily::Monospace)
                        .size(12.)
                        .color(p.text),
                ),
            );
            if icon_button(&mut g, icon::MAGNIFYING_GLASS_PLUS, "Zoomer", p.text2, 16.).clicked() {
                self.set_zoom(self.zoom * 1.5);
            }
            let (sep, _) = g.allocate_exact_size(vec2(5., 18.), Sense::hover());
            g.painter()
                .vline(sep.center().x, sep.y_range(), Stroke::new(1_f32, p.border));
            if icon_button(
                &mut g,
                icon::CORNERS_OUT,
                "Ajuster à la fenêtre",
                p.text2,
                16.,
            )
            .clicked()
            {
                self.set_zoom(1.);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                let copy = button(ui, "Copier       ", Btn::Primary, 34.);
                let chip = Rect::from_min_size(
                    pos2(copy.rect.right() - 30., copy.rect.center().y - 8.),
                    vec2(18., 16.),
                );
                ui.painter()
                    .rect_filled(chip, 4., Color32::from_white_alpha(46));
                ui.painter().text(
                    chip.center(),
                    Align2::CENTER_CENTER,
                    icon::ARROW_ELBOW_DOWN_LEFT,
                    FontId::proportional(11.),
                    Color32::WHITE,
                );
                if copy.clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    *action = Some(Action::Send(Command::Copy(self.id)));
                }
                let (save, resp) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                let resp = resp
                    .on_hover_text("Enregistrer le PNG dans Téléchargements")
                    .on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    ui.painter().rect_filled(save, 8., p.card_line);
                }
                ui.painter().text(
                    save.center(),
                    Align2::CENTER_CENTER,
                    icon::DOWNLOAD_SIMPLE,
                    FontId::proportional(17.),
                    if resp.hovered() { p.text } else { p.text2 },
                );
                if resp.clicked() {
                    *action = Some(Action::Send(Command::Save(self.id)));
                }
            });
        });
        back
    }
}
