#[path = "ui_privacy.rs"]
mod privacy_controls;
#[path = "ui_settings.rs"]
mod settings_view;
use crate::auth::Purpose;
use crate::theme::{self as th, Palette};
use crate::{
    history::{Entry, Settings, normalize, now},
    preview::Preview,
    shortcut_label,
    worker::Command,
};
use egui::{Color32 as C, RichText as Text, *};
use egui_phosphor::regular as icon;
use std::{collections::HashMap, sync::Arc};

pub enum Action {
    Screen,
    Authenticate(i64, Purpose),
    Hide,
    Quit,
    Login(bool),
    Send(Command),
    Start,
    ImportTheme,
    ExportTheme(th::Theme),
    /// Opens the system privacy pane, after hiding the popup.
    Permission(Permission),
    Relaunch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Permission {
    Accessibility,
    ScreenRecording,
}

/// Screen recording access as far as the popup knows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum ScreenAccess {
    #[default]
    Granted,
    /// A capture was refused for lack of permission.
    Missing,
    /// The settings were opened: macOS applies the change after a relaunch.
    Requested,
}

#[derive(Default)]
pub struct Popup {
    pub entries: Vec<Arc<Entry>>,
    pub warning: Option<String>,
    pub login: Option<bool>,
    pub demo: bool,
    pub prefs: bool,
    pub memory: bool,
    pub needs_permission: bool,
    pub authenticating: bool,
    pub screen_permission: ScreenAccess,
    unlocked: Option<privacy_controls::Unlocked>,
    exclusion: String,
    query: String,
    category: usize,
    selected: usize,
    pub(crate) pane: usize,
    confirm: bool,
    focus: bool,
    thumbs: HashMap<i64, TextureHandle>,
    preview: Option<Preview>,
    /// A theme being created, shown live until it is saved or dropped.
    draft: Option<th::Theme>,
    /// Opens the theme menu on the next frame (used for the rendered previews).
    pub(crate) open_theme_menu: bool,
}

/// Outer corner radius of the window.
pub(crate) const RADIUS: f32 = 14.;
const FOOTER: f32 = 41.;

pub(crate) fn pal(ui: &Ui) -> Palette {
    th::get(ui.ctx())
}

/// A 30 × 30 icon button with the design's soft hover background.
pub(crate) fn icon_button(ui: &mut Ui, g: &str, tip: &str, color: C, size: f32) -> Response {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(30., 30.), Sense::click());
    let resp = resp
        .on_hover_text(tip)
        .on_hover_cursor(CursorIcon::PointingHand);
    let hot = resp.hovered();
    if hot {
        ui.painter().rect_filled(r, 7., p.card_line);
    }
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        g,
        FontId::proportional(size),
        if hot { p.text } else { color },
    );
    resp
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Btn {
    Primary,
    Outline,
    Ghost,
    Danger,
    DangerFill,
}

/// A text button drawn like the design's, `height` tall.
pub(crate) fn button(ui: &mut Ui, label: &str, kind: Btn, height: f32) -> Response {
    let p = pal(ui);
    let size = if height >= 34. { 13. } else { 12. };
    let color = match kind {
        Btn::Primary | Btn::DangerFill => C::WHITE,
        Btn::Outline | Btn::Ghost => p.text2,
        Btn::Danger => p.danger,
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(size), color);
    let pad = if height >= 34. { 14. } else { 10. };
    let (r, resp) =
        ui.allocate_exact_size(vec2(galley.size().x + pad * 2., height), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let hot = resp.hovered();
    let radius = if height >= 34. { 8. } else { 7. };
    let (fill, stroke) = match kind {
        Btn::Primary => (
            if hot {
                p.accent.lerp_to_gamma(C::WHITE, 0.1)
            } else {
                p.accent
            },
            Stroke::NONE,
        ),
        Btn::DangerFill => (
            if hot {
                p.danger.gamma_multiply(0.85)
            } else {
                p.danger
            },
            Stroke::NONE,
        ),
        Btn::Outline => (
            if hot { p.card_line } else { C::TRANSPARENT },
            Stroke::new(1_f32, p.edge),
        ),
        Btn::Ghost => (if hot { p.card_line } else { C::TRANSPARENT }, Stroke::NONE),
        Btn::Danger => (
            if hot { p.danger_hover } else { C::TRANSPARENT },
            Stroke::new(1_f32, p.danger_button),
        ),
    };
    ui.painter()
        .rect(r, radius, fill, stroke, StrokeKind::Inside);
    ui.painter().galley(
        pos2(r.left() + pad, r.center().y - galley.size().y / 2.),
        galley,
        color,
    );
    resp
}

/// A key label such as `esc`, as in the footer (`small`) or the search field.
pub(crate) fn keycap(ui: &mut Ui, key: &str, small: bool) -> Response {
    let p = pal(ui);
    let (color, fill, line) = if small {
        (p.text2, p.raised, p.edge)
    } else {
        (p.muted, p.raised, p.border)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(key.to_owned(), FontId::monospace(11.), color);
    let pad = if small { vec2(5., 1.5) } else { vec2(6., 2.5) };
    let (r, resp) = ui.allocate_exact_size(galley.size() + pad * 2., Sense::hover());
    ui.painter().rect(
        r,
        if small { 4. } else { 5. },
        fill,
        Stroke::new(1_f32, line),
        StrokeKind::Inside,
    );
    ui.painter().galley(r.min + pad, galley, color);
    resp
}

/// Segmented control: `equal` gives every segment the same width.
pub(crate) fn segmented(ui: &mut Ui, labels: &[&str], current: &mut usize, equal: bool) -> bool {
    let p = pal(ui);
    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
    ui.painter().rect(
        outer,
        10.,
        p.inset,
        Stroke::new(1_f32, p.line),
        StrokeKind::Inside,
    );
    let inner = outer.shrink(5.);
    let gap = 2.;
    let font = FontId::proportional(13.);
    let widths: Vec<f32> = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap((*l).to_owned(), font.clone(), C::WHITE)
                .size()
                .x
        })
        .collect();
    let room = inner.width() - gap * (labels.len() - 1) as f32;
    let extra = (room - widths.iter().sum::<f32>()) / labels.len() as f32;
    let mut x = inner.left();
    let mut clicked = false;
    for (i, label) in labels.iter().enumerate() {
        let w = if equal {
            room / labels.len() as f32
        } else {
            widths[i] + extra
        };
        let r = Rect::from_min_size(pos2(x, inner.top()), vec2(w, inner.height()));
        x += w + gap;
        let resp = ui
            .interact(r, ui.id().with(("segment", label)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if resp.clicked() {
            *current = i;
            clicked = true;
        }
        let on = *current == i;
        if on {
            ui.painter().rect_filled(r, 7., p.accent);
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if on {
                C::WHITE
            } else if resp.hovered() {
                p.text
            } else {
                p.text3
            },
        );
    }
    clicked
}

/// A bordered box like the design's notices: `fill`, `line` and a leading icon.
pub(crate) fn notice(
    ui: &mut Ui,
    fill: C,
    line: C,
    content: impl FnOnce(&mut Ui),
) -> InnerResponse<()> {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1_f32, line))
        .corner_radius(10.)
        .inner_margin(Margin {
            left: 12,
            right: 10,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(10., 8.);
            content(ui);
        })
}

/// Paints the application mark: two rounded squares in a small tile.
fn logo(ui: &mut Ui) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(30., 30.), Sense::hover());
    ui.painter().rect(
        r,
        8.,
        p.raised,
        Stroke::new(1_f32, p.edge),
        StrokeKind::Inside,
    );
    let unit = 18. / 24.;
    let origin = r.center() - vec2(9., 9.);
    let square = |x: f32| Rect::from_min_size(origin + vec2(x, x) * unit, vec2(13., 13.) * unit);
    let stroke = Stroke::new(1.8 * unit * 1.2, p.logo_stroke);
    ui.painter()
        .rect_stroke(square(3.), 3. * unit, stroke, StrokeKind::Middle);
    ui.painter().rect(
        square(8.),
        3. * unit,
        p.logo_fill,
        stroke,
        StrokeKind::Middle,
    );
}

/// A full-width footer stuck to the bottom of the window, `height` tall.
pub(crate) fn footer(ui: &mut Ui, height: f32, content: impl FnOnce(&mut Ui)) {
    let p = pal(ui);
    let full = ui
        .ctx()
        .data(|d| d.get_temp::<Rect>(Id::new("cybercopy-panel")))
        .unwrap_or(ui.max_rect());
    let r = Rect::from_min_max(pos2(full.left(), full.bottom() - height), full.max);
    let round = (RADIUS - 1.) as u8;
    ui.painter().rect_filled(
        r.shrink(1.).with_min_y(r.top()),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: round,
            se: round,
        },
        p.footer,
    );
    ui.painter()
        .hline(r.x_range(), r.top() + 0.5, Stroke::new(1_f32, p.line));
    let inner = Rect::from_min_max(r.min + vec2(14., 1.), r.max - vec2(14., 0.));
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
        content,
    );
}

fn button_width(ui: &Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.), C::WHITE)
        .size()
        .x
        + 20.
}

/// A compact notice: icon, wrapped text, then controls on the right, laid
/// out by `trailing` in `trailing_w` points.
pub(crate) fn banner(
    ui: &mut Ui,
    (fill, line): (C, C),
    (glyph, ink): (&str, C),
    text: &str,
    text_color: C,
    trailing_w: f32,
    trailing: impl FnOnce(&mut Ui),
) {
    let width = ui.available_width();
    let text_left = 38.;
    let text_w = width - text_left - 10. - trailing_w - if trailing_w > 0. { 10. } else { 0. };
    let galley = ui.painter().layout(
        text.to_owned(),
        FontId::proportional(12.),
        text_color,
        text_w,
    );
    let h = galley.size().y.max(28.) + 20.;
    let (r, _) = ui.allocate_exact_size(vec2(width, h), Sense::hover());
    ui.painter()
        .rect(r, 10., fill, Stroke::new(1_f32, line), StrokeKind::Inside);
    ui.painter().text(
        pos2(r.left() + 20., r.center().y),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(16.),
        ink,
    );
    let gh = galley.size().y;
    ui.painter().galley(
        pos2(r.left() + text_left, r.center().y - gh / 2.),
        galley,
        text_color,
    );
    let controls = Rect::from_min_max(
        pos2(r.right() - 10. - trailing_w, r.top()),
        pos2(r.right() - 10., r.bottom()),
    );
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(controls)
            .layout(Layout::right_to_left(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 6.;
    trailing(&mut child);
}

pub(crate) fn age(date: i64) -> String {
    match (now() - date).max(0) {
        0..60 => "à l’instant".into(),
        n @ 60..3600 => format!("{} min", n / 60),
        n @ 3600..86400 => format!("{} h", n / 3600),
        n => format!("{} j", n / 86400),
    }
}
fn activate_entry(e: &Entry) -> Action {
    if e.secret.is_some() {
        Action::Authenticate(e.id, Purpose::Paste)
    } else {
        Action::Send(Command::Restore(e.id))
    }
}

impl Popup {
    pub fn image_status(&mut self, id: i64, msg: &'static str) {
        if let Some(view) = &mut self.preview
            && view.id == id
        {
            view.status = Some(msg);
        }
    }
    pub fn open_preview(&mut self, entry: &Entry) -> Command {
        self.preview = Some(Preview::new(entry));
        Command::Preview(entry.id)
    }

    pub fn receive_preview(&mut self, ctx: &Context, id: i64, data: Option<ColorImage>) {
        // A late worker response must not reopen an image after closing the popup.
        let Some(view) = &mut self.preview else {
            return;
        };
        if view.id != id {
            return;
        }
        if let Some(data) = data {
            view.texture = Some(ctx.load_texture("image-preview", data, TextureOptions::LINEAR));
        } else {
            self.preview = None;
            self.warning = Some("Impossible d’afficher cette image.".into());
        }
    }

    pub fn is_revealing(&self) -> bool {
        self.unlocked.is_some()
    }

    pub fn reset(&mut self) {
        self.unlocked = None;
        self.authenticating = false;
        self.exclusion.clear();
        self.preview = None;
        self.query.clear();
        self.category = 0;
        self.selected = 0;
        self.prefs = false;
        self.focus = true;
        self.confirm = false;
        self.draft = None;
    }
    /// Starts the "new theme" editor from `theme`.
    pub(crate) fn start_draft(&mut self, theme: th::Theme) {
        self.draft = Some(theme);
    }
    pub fn rows(&mut self, rows: Vec<Arc<Entry>>) {
        self.thumbs.retain(|id, _| rows.iter().any(|e| e.id == *id));
        if let Some(view) = &self.preview
            && !rows.iter().any(|e| e.id == view.id)
        {
            self.preview = None;
        }
        if let Some(view) = &self.unlocked
            && !rows.iter().any(|e| e.id == view.id)
        {
            self.unlocked = None;
        }
        self.entries = rows;
    }
    pub fn draw(&mut self, ctx: &Context, s: &mut Settings) -> Option<Action> {
        let mut action = None;
        let theme = self
            .draft
            .clone()
            .unwrap_or_else(|| th::resolve(ctx, s.theme.as_deref(), s.dark, &s.themes));
        let p = theme.palette();
        th::apply(ctx, p);
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !egui::Popup::is_any_open(ctx) {
            if self.unlocked.take().is_some() || self.preview.take().is_some() {
                self.focus = false; // Preserve the history scroll offset on return.
            } else if self.draft.take().is_some() {
            } else if self.prefs {
                self.reset()
            } else {
                return Some(Action::Hide);
            }
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let full = ui.max_rect();
            ui.ctx()
                .data_mut(|d| d.insert_temp(Id::new("cybercopy-panel"), full));
            ui.painter().rect(
                full,
                RADIUS,
                p.panel,
                Stroke::new(1_f32, p.border),
                StrokeKind::Inside,
            );
            ui.spacing_mut().item_spacing = vec2(8., 0.);
            ui.spacing_mut().interact_size.y = 23.;
            ui.spacing_mut().button_padding = vec2(8., 4.);
            if let Some(view) = &mut self.preview {
                if view.draw(ui, &mut action) {
                    self.preview = None;
                    ctx.request_repaint();
                }
                return;
            }
            let body = Rect::from_min_max(full.min + vec2(14., 14.), full.max - vec2(14., 0.));
            let mut body_ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(body)
                    .layout(Layout::top_down(Align::Min)),
            );
            let ui = &mut body_ui;
            if self.secret_view(ui) {
                return;
            }
            self.header(ui, s, &mut action);
            ui.add_space(12.);
            if s.enabled && !self.prefs {
                self.permission_banners(ui, s, &mut action);
            }
            if let Some(msg) = self.warning.clone() {
                let p = pal(ui);
                let mut close = false;
                banner(
                    ui,
                    (p.danger_bg, p.danger_line),
                    (icon::WARNING_CIRCLE, p.danger),
                    &msg,
                    p.danger,
                    30.,
                    |ui| {
                        close = icon_button(ui, icon::X, "Fermer", p.danger, 14.).clicked();
                    },
                );
                if close {
                    self.warning = None;
                }
                ui.add_space(12.);
            }
            if !s.enabled {
                self.welcome(ui, s, &mut action)
            } else if self.prefs {
                self.settings(ui, s, &mut action)
            } else {
                self.history(ui, s, &mut action)
            }
        });
        action
    }

    fn header(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 30.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 10.;
                if self.prefs {
                    ui.add_space(-4.);
                    if icon_button(ui, icon::ARROW_LEFT, "Retour à la liste", p.text2, 17.)
                        .clicked()
                    {
                        self.reset()
                    }
                    ui.add_space(-2.);
                } else {
                    ui.add_space(2.);
                    logo(ui);
                }
                ui.label(
                    Text::new(if self.prefs { "Réglages" } else { "CyberCopy" })
                        .strong()
                        .size(16.)
                        .color(p.text),
                );
                if s.enabled && !self.prefs {
                    self.badge(ui, s);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 0.;
                    if icon_button(ui, icon::X, "Masquer", p.muted, 16.).clicked() {
                        *action = Some(Action::Hide)
                    }
                    if s.enabled && !self.prefs {
                        if icon_button(ui, icon::GEAR_SIX, "Réglages", p.muted, 16.).clicked() {
                            self.prefs = true
                        }
                        let (g, tip) = if s.paused {
                            (icon::PLAY, "Reprendre")
                        } else {
                            (icon::PAUSE, "Mettre en pause")
                        };
                        if icon_button(ui, g, tip, p.muted, 16.).clicked() {
                            s.paused = !s.paused;
                        }
                        if icon_button(
                            ui,
                            icon::CAMERA,
                            &format!(
                                "Capturer l’écran · {}",
                                crate::screen::shortcut_keys().join(" + ")
                            ),
                            p.muted,
                            16.,
                        )
                        .clicked()
                        {
                            *action = Some(Action::Screen);
                        }
                    }
                });
            },
        );
    }

    fn badge(&self, ui: &mut Ui, s: &Settings) {
        let p = pal(ui);
        let (label, color, fill) = if self.demo {
            ("Démo", p.accent_text, p.glyph_bg)
        } else if !s.recording() {
            ("En pause", p.warn, p.warn_bg)
        } else if self.memory {
            ("Mémoire", p.accent_text, p.glyph_bg)
        } else {
            ("Actif", p.success, p.success_bg)
        };
        let text = ui
            .painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(11.), color);
        let (rect, _) = ui.allocate_exact_size(vec2(text.size().x + 28., 20.), Sense::hover());
        ui.painter().rect_filled(rect, 6., fill);
        ui.painter()
            .circle_filled(rect.left_center() + vec2(11., 0.), 3., color);
        ui.painter().galley(
            rect.left_center() + vec2(20., -text.size().y / 2.),
            text,
            color,
        );
    }

    fn permission_banners(&mut self, ui: &mut Ui, s: &Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        let colors = (p.notice, p.notice_line);
        if s.direct_paste && self.needs_permission && !self.demo {
            let w = button_width(ui, "Autoriser");
            banner(
                ui,
                colors,
                (icon::INFO, p.accent_text),
                "Mode copie seule. Autorise l’Accessibilité pour coller directement.",
                p.text2,
                w,
                |ui| {
                    if button(ui, "Autoriser", Btn::Primary, 28.).clicked() {
                        *action = Some(Action::Permission(Permission::Accessibility));
                    }
                },
            );
            ui.add_space(12.);
        }
        let (text, label) = match self.screen_permission {
            ScreenAccess::Granted => return,
            ScreenAccess::Missing => (
                "Capture d’écran non autorisée. Autorise l’Enregistrement de l’écran pour CyberCopy.",
                "Autoriser",
            ),
            ScreenAccess::Requested => (
                "Une fois l’Enregistrement de l’écran autorisé, relance CyberCopy pour capturer.",
                "Relancer",
            ),
        };
        let w = button_width(ui, label) + 36.;
        let mut close = false;
        let state = self.screen_permission;
        let mut next = state;
        banner(
            ui,
            colors,
            (icon::CAMERA, p.accent_text),
            text,
            p.text2,
            w,
            |ui| {
                close = icon_button(ui, icon::X, "Masquer", p.muted, 14.).clicked();
                if button(ui, label, Btn::Primary, 28.).clicked() {
                    *action = Some(if state == ScreenAccess::Missing {
                        next = ScreenAccess::Requested;
                        Action::Permission(Permission::ScreenRecording)
                    } else {
                        Action::Relaunch
                    });
                }
            },
        );
        self.screen_permission = if close { ScreenAccess::Granted } else { next };
        ui.add_space(12.);
    }

    fn welcome(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        ui.add_space(14.);
        ui.label(
            Text::new("Retrouve tes copies")
                .size(26.)
                .strong()
                .color(p.text),
        );
        ui.add_space(6.);
        ui.add(
            Label::new(
                Text::new("Un clic dans la barre des menus ou un raccourci suffit pour retrouver un texte ou une image.")
                    .color(p.text3)
                    .size(14.),
            )
            .wrap(),
        );
        ui.add_space(18.);
        let storage = if cfg!(target_os = "macos") {
            "Historique local chiffré, clé dans le Trousseau."
        } else {
            "Historique en mémoire jusqu’à la fermeture."
        };
        for (symbol, title, detail) in [
            (
                icon::KEYBOARD,
                shortcut_label(s.shortcut),
                "Ouvrir la recherche depuis une autre application.",
            ),
            (
                icon::CLOCK_COUNTER_CLOCKWISE,
                "7 jours · 500 copies",
                storage,
            ),
            (
                icon::SHIELD_CHECK,
                "Tu gardes le contrôle",
                "Les mots de passe ne sont pas toujours identifiables. Utilise la pause avant une copie confidentielle.",
            ),
        ] {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 12.;
                let (r, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                ui.painter().rect_filled(r, 8., p.glyph_bg);
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(20.),
                    p.accent_text,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 3.;
                    ui.label(Text::new(title).strong().size(14.).color(p.text));
                    ui.add(Label::new(Text::new(detail).color(p.muted).size(12.)).wrap());
                });
            });
            ui.add_space(14.);
        }
        if let Some(login) = &mut self.login {
            settings_view::card(ui, |ui| {
                settings_view::switch_row(
                    ui,
                    "Lancer CyberCopy à l’ouverture de session",
                    None,
                    login,
                );
            });
            ui.add_space(14.);
        }
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
        let hot = resp.hovered();
        ui.painter().rect_filled(
            r,
            10.,
            if hot {
                p.accent.lerp_to_gamma(C::WHITE, 0.1)
            } else {
                p.accent
            },
        );
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            "Activer la capture",
            FontId::proportional(15.),
            C::WHITE,
        );
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            s.enabled = true;
            self.reset();
            *action = Some(Action::Start);
        }
        ui.add_space(8.);
        ui.vertical_centered(|ui| {
            if button(ui, "Quitter", Btn::Ghost, 30.).clicked() {
                *action = Some(Action::Quit);
            }
        });
    }

    fn history(&mut self, ui: &mut Ui, s: &Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        let mut reset_scroll = self.focus;
        let arrow = ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                1
            } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                -1
            } else {
                0
            }
        });
        let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
        // Search field with the accent border and its soft halo.
        let (field, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
        let edit_id = ui.make_persistent_id("query");
        let focused = self.focus || ui.memory(|m| m.has_focus(edit_id));
        let painter = ui.painter();
        if focused {
            painter.rect_stroke(field, 10., Stroke::new(3_f32, p.halo), StrokeKind::Outside);
        }
        painter.rect(
            field,
            10.,
            p.inset,
            Stroke::new(1_f32, if focused { p.accent } else { p.edge }),
            StrokeKind::Inside,
        );
        painter.text(
            field.left_center() + vec2(20., 0.),
            Align2::CENTER_CENTER,
            icon::MAGNIFYING_GLASS,
            FontId::proportional(17.),
            p.muted,
        );
        let edit_rect = Rect::from_min_max(
            pos2(field.left() + 38., field.center().y - 10.),
            pos2(field.right() - 52., field.center().y + 10.),
        );
        let edit = ui.new_child(UiBuilder::new().max_rect(edit_rect)).add(
            TextEdit::singleline(&mut self.query)
                .id(edit_id)
                .font(FontId::proportional(14.))
                .text_color(p.text)
                .frame(false)
                .margin(Margin::ZERO)
                .desired_width(edit_rect.width())
                .hint_text(Text::new("Rechercher dans les copies…").color(p.muted)),
        );
        let mut cap = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(field.right() - 50., field.top()),
                    pos2(field.right() - 8., field.bottom()),
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        let find = if cfg!(target_os = "macos") {
            format!("{}F", icon::COMMAND)
        } else {
            "Ctrl F".to_owned()
        };
        keycap(&mut cap, &find, false);
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F))
            && let Some(mut state) = TextEdit::load_state(ui.ctx(), edit.id)
        {
            state.cursor.set_char_range(Some(text::CCursorRange::two(
                text::CCursor::new(0),
                text::CCursor::new(self.query.chars().count()),
            )));
            state.store(ui.ctx(), edit.id);
        }
        if self.focus || !edit.has_focus() {
            edit.request_focus();
            self.focus = false;
        }
        if edit.changed() {
            reset_scroll = true;
            self.selected = 0;
        }
        ui.add_space(12.);
        let labels = ["Tout", "Textes", "Images", "Épinglés", "Secrets"];
        if segmented(
            ui,
            &labels[..if s.show_masked { 5 } else { 4 }],
            &mut self.category,
            true,
        ) {
            reset_scroll = true;
            self.selected = 0;
        }
        if self.category == 4 && !s.show_masked {
            self.category = 0;
        }
        ui.add_space(10.);
        let q = normalize(self.query.trim());
        let items: Vec<_> = self
            .entries
            .iter()
            .filter(|e| {
                if e.secret.is_some() && !s.show_masked {
                    return false;
                }
                let show = match self.category {
                    1 => e.thumb.is_none(),
                    2 => e.thumb.is_some(),
                    3 => e.pinned,
                    4 => e.secret.is_some(),
                    _ => true,
                };
                show && e.search.contains(&q)
            })
            .cloned()
            .collect();
        let count = items.len();
        self.selected = self
            .selected
            .saturating_add_signed(arrow)
            .min(count.saturating_sub(1));
        if enter && let Some(item) = items.get(self.selected) {
            *action = Some(activate_entry(item));
        }
        let bottom = ui.max_rect().bottom() - FOOTER - 8.;
        let height = (bottom - ui.cursor().top()).max(40.);
        // The list hangs 6 px left of the body, as in the design (8 px from the edge).
        let list = Rect::from_min_size(
            pos2(ui.max_rect().left() - 6., ui.cursor().top()),
            vec2(ui.available_width() + 16., height),
        );
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            if count == 0 {
                ui.add_space((height / 2. - 55.).max(0.));
                ui.vertical_centered(|ui| {
                    ui.label(
                        Text::new(if self.entries.is_empty() {
                            icon::CLIPBOARD_TEXT
                        } else {
                            icon::MAGNIFYING_GLASS
                        })
                        .size(40.)
                        .color(p.accent_text),
                    );
                    ui.add_space(8.);
                    let (title, detail) = if !self.entries.is_empty() {
                        (
                            "Aucun résultat",
                            "Essaie un autre filtre ou une autre recherche.",
                        )
                    } else if !s.recording() {
                        (
                            "Capture suspendue",
                            "Vérifie les options de capture dans les réglages.",
                        )
                    } else {
                        (
                            "Aucune copie pour le moment",
                            "Copie un texte ou une image pour le retrouver ici.",
                        )
                    };
                    ui.label(Text::new(title).strong().size(15.).color(p.text));
                    ui.add_space(4.);
                    ui.label(Text::new(detail).color(p.muted).size(13.));
                });
                return;
            }
            ui.spacing_mut().item_spacing.y = 2.;
            ui.spacing_mut().scroll.bar_width = 6.;
            ui.spacing_mut().scroll.floating_allocated_width = 0.;
            let mut scroll = ScrollArea::vertical()
                .id_salt("history_list")
                .max_height(height)
                .auto_shrink(false);
            if reset_scroll {
                scroll = scroll.vertical_scroll_offset(0.);
            } else if arrow != 0 {
                scroll = scroll.vertical_scroll_offset(
                    ((self.selected + 1) as f32 * 58. - height / 2.).max(0.),
                );
            }
            scroll.show_rows(ui, 56., count, |ui, range| {
                ui.set_max_width(ui.available_width() - 10.);
                for i in range {
                    self.row(ui, &items[i], i, s, action);
                }
            });
        });
        let paste =
            cfg!(target_os = "macos") && s.direct_paste && !self.demo && !self.needs_permission;
        footer(ui, FOOTER, |ui| {
            ui.label(
                Text::new(format!(
                    "{count} élément{}",
                    if count > 1 { "s" } else { "" }
                ))
                .family(FontFamily::Monospace)
                .color(p.text3)
                .size(12.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (key, label) in [
                    ("esc".to_owned(), "Fermer"),
                    (
                        icon::ARROW_ELBOW_DOWN_LEFT.to_owned(),
                        if paste { "Coller" } else { "Copier" },
                    ),
                    ("↑↓".to_owned(), "Naviguer"),
                ] {
                    ui.label(Text::new(label).size(11.).color(p.muted));
                    ui.add_space(-3.);
                    keycap(ui, &key, true);
                    ui.add_space(6.);
                }
            });
        });
    }

    fn row(&mut self, ui: &mut Ui, e: &Entry, i: usize, s: &Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::hover());
        let hovered = ui.rect_contains_pointer(r);
        let selected = self.selected == i;
        let is_image = e.thumb.is_some();
        let protected = e.secret.is_some();
        let hit = ui
            .interact(r, ui.id().with(("row", e.id)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if hit.clicked() {
            *action = Some(activate_entry(e));
        }
        hit.on_hover_ui(|ui| {
            ui.label(&e.source);
            if e.source.starts_with("≈ ") {
                ui.label("Application estimée d’après la fenêtre active lors de la copie.");
            }
            if protected {
                ui.label("Authentification requise. Après utilisation, le secret reste dans le presse-papiers.");
            }
        });
        let painter = ui.painter().clone();
        if selected {
            painter.rect(
                r,
                10.,
                p.selected,
                Stroke::new(1_f32, p.selected_line),
                StrokeKind::Inside,
            );
        } else if hovered {
            painter.rect_filled(r, 10., p.raised);
        }
        let lead = Rect::from_min_size(r.min + vec2(8., 8.), vec2(40., 40.));
        let link = e.title.starts_with("https://") || e.title.starts_with("http://");
        let thumb = if s.thumbnails
            && let Some(bytes) = &e.thumb
        {
            self.texture(ui.ctx(), e.id, bytes).cloned()
        } else {
            None
        };
        if let Some(texture) = thumb {
            // Cover the square tile, cropping the longer side.
            let size = texture.size_vec2();
            let (w, h) = if size.x > size.y {
                (size.y / size.x, 1.)
            } else {
                (1., size.x / size.y)
            };
            let uv = Rect::from_center_size(pos2(0.5, 0.5), vec2(w, h));
            painter.rect_filled(lead, 8., p.inset);
            Image::from_texture((texture.id(), size))
                .uv(uv)
                .corner_radius(8)
                .paint_at(ui, lead);
            painter.rect_stroke(lead, 8., Stroke::new(1_f32, p.edge), StrokeKind::Inside);
        } else {
            let (symbol, ink, fill) = if protected {
                (icon::LOCK_SIMPLE, p.warn, p.warn_bg)
            } else if link {
                let teal = if p.dark {
                    C::from_rgb(74, 214, 199)
                } else {
                    C::from_rgb(7, 128, 121)
                };
                (icon::LINK, teal, teal.gamma_multiply(0.14))
            } else if is_image {
                (icon::IMAGE, p.accent_text, p.glyph_bg)
            } else if e.source.contains("Terminal") {
                (icon::TERMINAL_WINDOW, p.text3, p.raised)
            } else {
                (icon::TEXT_T, p.accent_text, p.glyph_bg)
            };
            painter.rect_filled(lead, 8., fill);
            painter.text(
                lead.center(),
                Align2::CENTER_CENTER,
                symbol,
                FontId::proportional(18.),
                ink,
            );
        }
        // Trailing controls, from the right edge.
        let mut right = r.right() - 8.;
        let mut controls = vec![];
        if selected || hovered {
            controls.push((icon::TRASH, "Supprimer", 1));
            controls.push((
                icon::PUSH_PIN,
                if e.pinned {
                    "Désépingler"
                } else {
                    "Épingler"
                },
                0,
            ));
        }
        let mut slots = vec![];
        for (g, tip, j) in controls {
            let c = Rect::from_min_size(pos2(right - 30., r.center().y - 15.), vec2(30., 30.));
            right -= 32.;
            slots.push((c, g, tip, j));
        }
        if !(selected || hovered) && e.pinned {
            painter.text(
                pos2(right - 7., r.center().y),
                Align2::CENTER_CENTER,
                egui_phosphor::fill::PUSH_PIN,
                th::fill_font(14.),
                p.accent_text,
            );
            right -= 22.;
        }
        let eye = (is_image || protected).then(|| {
            let c = Rect::from_min_size(pos2(right - 30., r.center().y - 15.), vec2(30., 30.));
            right -= 32.;
            c
        });
        let text_left = lead.right() + 12.;
        let max_width = (right - text_left - 4.).max(20.);
        let mut job = text::LayoutJob::simple_singleline(
            e.secret
                .as_ref()
                .map(|kind| format!("••••••••   {kind}"))
                .unwrap_or_else(|| e.title.replace('\n', " ")),
            FontId::proportional(14.),
            p.text,
        );
        job.wrap.max_width = max_width;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        painter.galley(
            pos2(text_left, r.top() + 11.),
            painter.layout_job(job),
            p.text,
        );
        let mut detail = text::LayoutJob::default();
        let small = |family: FontFamily, color: C| TextFormat {
            font_id: FontId::new(11., family),
            color,
            ..Default::default()
        };
        detail.append(&age(e.date), 0., small(FontFamily::Monospace, p.text3));
        detail.append("·", 6., small(FontFamily::Proportional, p.muted));
        detail.append(&e.source, 6., small(FontFamily::Proportional, p.muted));
        detail.wrap.max_rows = 1;
        detail.wrap.max_width = max_width;
        detail.wrap.break_anywhere = true;
        painter.galley(
            pos2(text_left, r.top() + 31.),
            painter.layout_job(detail),
            p.muted,
        );
        if let Some(c) = eye {
            let motion = e.format != crate::history::Format::Png;
            let resp = ui
                .interact(c, ui.id().with(("preview", e.id)), Sense::click())
                .on_hover_text(if protected {
                    "Afficher 15 s après authentification"
                } else if motion {
                    "Lire dans Coup d’œil"
                } else {
                    "Voir l’image sans la coller"
                })
                .on_hover_cursor(CursorIcon::PointingHand);
            if hovered || selected {
                if resp.hovered() {
                    painter.rect_filled(c, 7., p.card_line);
                }
                painter.text(
                    c.center(),
                    Align2::CENTER_CENTER,
                    if motion { icon::PLAY_CIRCLE } else { icon::EYE },
                    FontId::proportional(17.),
                    p.accent_text,
                );
            }
            if resp.clicked() {
                *action = Some(if protected {
                    Action::Authenticate(e.id, Purpose::View)
                } else if motion {
                    Action::Send(Command::Preview(e.id))
                } else {
                    Action::Send(self.open_preview(e))
                });
            }
        }
        for (c, g, tip, j) in slots {
            let resp = ui
                .interact(c, ui.id().with((e.id, j)), Sense::click())
                .on_hover_text(tip)
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.hovered() {
                painter.rect_filled(c, 7., p.card_line);
            }
            let (g, font, col) = match (j, resp.hovered()) {
                (1, true) => (g, FontId::proportional(16.), p.danger),
                (0, _) if e.pinned => (
                    egui_phosphor::fill::PUSH_PIN,
                    th::fill_font(16.),
                    p.accent_text,
                ),
                (_, true) => (g, FontId::proportional(16.), p.text),
                _ => (g, FontId::proportional(16.), p.text3),
            };
            painter.text(c.center(), Align2::CENTER_CENTER, g, font, col);
            if resp.clicked() {
                *action = Some(Action::Send(if j == 0 {
                    Command::Pin(e.id)
                } else {
                    Command::Remove(Some(e.id))
                }));
            }
        }
    }

    fn texture(&mut self, ctx: &Context, id: i64, bytes: &[u8]) -> Option<&TextureHandle> {
        if let std::collections::hash_map::Entry::Vacant(slot) = self.thumbs.entry(id) {
            let img = image::load_from_memory(bytes).ok()?.into_rgba8();
            let data = ColorImage::from_rgba_unmultiplied(
                [img.width() as usize, img.height() as usize],
                img.as_raw(),
            );
            slot.insert(ctx.load_texture(format!("thumb-{id}"), data, TextureOptions::LINEAR));
        }
        self.thumbs.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{Clip, History};

    pub(super) fn frame(
        ctx: &Context,
        popup: &mut Popup,
        s: &mut Settings,
        events: Vec<Event>,
    ) -> Option<Action> {
        let fonts = Id::new("test-fonts");
        if ctx.data(|d| d.get_temp::<bool>(fonts)).is_none() {
            ctx.set_fonts(th::fonts());
            ctx.data_mut(|d| d.insert_temp(fonts, true));
        }
        let mut action = None;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(442., 632.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            if let Some(a) = popup.draw(ctx, s) {
                action = Some(a);
            }
        });
        action
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn search_select_restore_and_escape() -> anyhow::Result<()> {
        let ctx = Context::default();
        let mut s = Settings {
            enabled: true,
            ..Default::default()
        };
        let mut popup = Popup::default();
        let mut h = History::memory()?;
        for t in ["Résumé du lundi", "Résumé du mardi", "Réunion"] {
            h.add(Clip::Text(t.into()), &s)?;
        }
        popup.rows(h.list()?);
        popup.reset();
        frame(&ctx, &mut popup, &mut s, vec![]);
        frame(&ctx, &mut popup, &mut s, vec![Event::Text("resume".into())]);
        assert_eq!(popup.query, "resume");
        frame(&ctx, &mut popup, &mut s, vec![key(Key::ArrowDown)]);
        let Some(Action::Send(Command::Restore(id))) =
            frame(&ctx, &mut popup, &mut s, vec![key(Key::Enter)])
        else {
            panic!("missing restore action")
        };
        let selected = h.get(id)?;
        assert_eq!(selected, Clip::Text("Résumé du lundi".into()));
        let mut board = crate::platform::Board::new(true)?;
        board.restore(selected)?;
        assert_eq!(board.poll(&s)?, None);
        assert!(matches!(
            frame(&ctx, &mut popup, &mut s, vec![key(Key::Escape)]),
            Some(Action::Hide)
        ));
        Ok(())
    }

    pub(super) fn click(
        ctx: &Context,
        popup: &mut Popup,
        s: &mut Settings,
        pos: Pos2,
    ) -> Option<Action> {
        let mut action = None;
        for pressed in [true, false] {
            action = frame(
                ctx,
                popup,
                s,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            )
            .or(action);
        }
        action
    }
    #[test]
    fn first_launch_requires_activation() {
        let ctx = Context::default();
        let mut s = Settings::default();
        let mut popup = Popup {
            login: Some(true),
            ..Default::default()
        };
        frame(&ctx, &mut popup, &mut s, vec![]);
        assert!(!s.recording());
        assert!(matches!(
            click(&ctx, &mut popup, &mut s, pos2(200., WELCOME_BUTTON_Y)),
            Some(Action::Start)
        ));
        assert!(s.recording());
    }

    // Window coordinates of the main controls (442 × 632 window).
    const WELCOME_BUTTON_Y: f32 = 399.;
    const IMAGES_TAB: Pos2 = pos2(220., 132.);
    const FIRST_ROW: f32 = 176.;
    const EYE_X: f32 = 341.;
    const PAUSE: Pos2 = pos2(352., 29.);
    const GEAR: Pos2 = pos2(382., 29.);

    #[test]
    fn protected_row_requires_auth_for_eye_click_and_enter() -> anyhow::Result<()> {
        let ctx = Context::default();
        let mut s = Settings {
            enabled: true,
            ..Default::default()
        };
        let mut popup = Popup::default();
        let mut h = History::memory()?;
        h.add(Clip::Text("password: exemple".into()), &s)?;
        popup.rows(h.list()?);
        popup.reset();
        let id = popup.entries[0].id;
        frame(&ctx, &mut popup, &mut s, vec![]);
        assert!(
            matches!(click(&ctx, &mut popup, &mut s, pos2(EYE_X, FIRST_ROW)),
            Some(Action::Authenticate(i, Purpose::View)) if i == id)
        );
        assert!(
            matches!(click(&ctx, &mut popup, &mut s, pos2(120., FIRST_ROW)),
            Some(Action::Authenticate(i, Purpose::Paste)) if i == id)
        );
        assert!(
            matches!(frame(&ctx, &mut popup, &mut s, vec![key(Key::Enter)]),
            Some(Action::Authenticate(i, Purpose::Paste)) if i == id)
        );
        popup.reveal(id, zeroize::Zeroizing::new("exemple".into()));
        assert!(popup.is_revealing());
        assert!(frame(&ctx, &mut popup, &mut s, vec![key(Key::Escape)]).is_none());
        assert!(!popup.is_revealing());
        s.show_masked = false;
        assert!(frame(&ctx, &mut popup, &mut s, vec![key(Key::Enter)]).is_none());
        Ok(())
    }

    #[test]
    fn eye_opens_original_without_paste_and_keeps_search() -> anyhow::Result<()> {
        let ctx = Context::default();
        let mut s = Settings {
            enabled: true,
            thumbnails: false,
            ..Default::default()
        };
        let mut popup = Popup::default();
        let mut h = History::memory()?;
        h.add(crate::worker::demo_image()?, &s)?;
        h.add(Clip::Text("Une note".into()), &s)?;
        popup.rows(h.list()?);
        popup.reset();
        frame(&ctx, &mut popup, &mut s, vec![]);
        click(&ctx, &mut popup, &mut s, IMAGES_TAB);
        frame(&ctx, &mut popup, &mut s, vec![]);
        frame(&ctx, &mut popup, &mut s, vec![Event::Text("640".into())]);
        frame(&ctx, &mut popup, &mut s, vec![]);
        let Some(Action::Send(Command::Preview(id))) =
            click(&ctx, &mut popup, &mut s, pos2(EYE_X, FIRST_ROW))
        else {
            panic!("expected preview instead of restore");
        };
        let image = crate::worker::preview_image(h.get(id)?)?;
        assert_eq!(image.size, [640, 420]);
        popup.receive_preview(&ctx, id, Some(image));
        assert!(popup.preview.as_ref().unwrap().texture.is_some());
        assert!(
            matches!(frame(&ctx,&mut popup,&mut s,vec![key(Key::Enter)]),Some(Action::Send(Command::Copy(clicked))) if clicked==id)
        );
        assert!(frame(&ctx, &mut popup, &mut s, vec![key(Key::Escape)]).is_none());
        assert!(popup.preview.is_none());
        assert_eq!(popup.category, 2);
        assert_eq!(popup.query, "640");
        assert!(
            matches!(click(&ctx,&mut popup,&mut s,pos2(150., FIRST_ROW)), Some(Action::Send(Command::Restore(clicked))) if clicked==id)
        );
        Ok(())
    }

    #[test]
    fn closed_or_removed_images_ignore_late_previews() -> anyhow::Result<()> {
        let ctx = Context::default();
        let mut h = History::memory()?;
        h.add(crate::worker::demo_image()?, &Settings::default())?;
        let image = h.list()?.pop().unwrap();
        let mut popup = Popup::default();
        popup.rows(vec![image.clone()]);
        popup.open_preview(&image);
        popup.reset();
        popup.receive_preview(&ctx, image.id, None);
        assert!(popup.preview.is_none() && popup.warning.is_none());
        popup.open_preview(&image);
        popup.rows(vec![]);
        popup.receive_preview(
            &ctx,
            image.id,
            Some(crate::worker::preview_image(h.get(image.id)?)?),
        );
        assert!(popup.preview.is_none());
        assert!(crate::worker::preview_image(Clip::Text("Texte".into())).is_err());
        Ok(())
    }

    #[test]
    fn mouse_filter_pause_and_settings() -> anyhow::Result<()> {
        let ctx = Context::default();
        let mut s = Settings {
            enabled: true,
            ..Default::default()
        };
        let mut popup = Popup::default();
        let mut h = History::memory()?;
        h.add(
            Clip::Image(crate::history::png(&image::DynamicImage::new_rgba8(
                100, 50,
            ))?),
            &s,
        )?;
        h.add(Clip::Text("Nouveau".into()), &s)?;
        popup.rows(h.list()?);
        popup.reset();
        frame(&ctx, &mut popup, &mut s, vec![]);
        click(&ctx, &mut popup, &mut s, IMAGES_TAB);
        assert_eq!(popup.category, 2);
        frame(&ctx, &mut popup, &mut s, vec![]);
        let Some(Action::Send(Command::Restore(id))) =
            click(&ctx, &mut popup, &mut s, pos2(150., FIRST_ROW))
        else {
            panic!("image not selected")
        };
        assert!(matches!(h.get(id)?, Clip::Image(_)));
        click(&ctx, &mut popup, &mut s, PAUSE);
        assert!(s.paused);
        click(&ctx, &mut popup, &mut s, GEAR);
        assert!(popup.prefs);
        Ok(())
    }
}
