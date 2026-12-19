#[path = "ui_privacy.rs"]
mod privacy_controls;
use crate::auth::Purpose;
use crate::{
    history::{Entry, MIB, Settings, normalize, now},
    preview::Preview,
    shortcut_label,
    worker::Command,
};
use egui::{Color32 as C, RichText as Text, *};
use egui_phosphor::regular as icon;
use std::{collections::HashMap, sync::Arc};

pub enum Action {
    #[cfg(target_os = "macos")]
    Screen,
    Authenticate(i64, Purpose),
    Hide,
    Quit,
    Login(bool),
    Send(Command),
    Start,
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
    unlocked: Option<privacy_controls::Unlocked>,
    exclusion: String,
    query: String,
    category: usize,
    selected: usize,
    pane: usize,
    confirm: bool,
    focus: bool,
    thumbs: HashMap<i64, TextureHandle>,
    preview: Option<Preview>,
}
pub(crate) const VIOLET: C = C::from_rgb(80, 67, 233);
const RED: C = C::from_rgb(217, 78, 94);
pub(crate) fn glyph(ui: &mut Ui, g: &str, name: &str) -> bool {
    ui.add_sized(
        [28., 28.],
        Button::new(Text::new(g).size(18.).color(muted(ui))).frame(false),
    )
    .on_hover_text(name)
    .clicked()
}

pub(crate) fn muted(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(167, 170, 192)
    } else {
        C::from_rgb(99, 105, 129)
    }
}
fn accent(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(173, 160, 255)
    } else {
        VIOLET
    }
}
fn tint(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(39, 39, 72)
    } else {
        C::from_rgb(239, 236, 255)
    }
}
fn inset(ui: &Ui) -> C {
    if ui.visuals().dark_mode {
        C::from_rgb(12, 17, 26)
    } else {
        C::from_rgb(244, 245, 249)
    }
}
fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(inset(ui))
        .corner_radius(10.)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}
fn tabs(ui: &mut Ui, labels: &[&str], current: &mut usize) -> bool {
    let mut clicked = false;
    Frame::new()
        .fill(inset(ui))
        .inner_margin(3)
        .corner_radius(9.)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                ui.spacing_mut().button_padding.x = 1.;
                let w = (ui.available_width() + 2.) / labels.len() as f32 - 2.;
                for (idx, label) in labels.iter().enumerate() {
                    let on = *current == idx;
                    let button = Button::new(Text::new(*label).size(12.5).color(if on {
                        C::WHITE
                    } else {
                        muted(ui)
                    }))
                    .corner_radius(6.)
                    .fill(if on { VIOLET } else { C::TRANSPARENT })
                    .stroke(Stroke::NONE);
                    if ui.add_sized([w, 26.], button).clicked() {
                        *current = idx;
                        clicked = true;
                    }
                }
            });
        });
    clicked
}
fn switch(ui: &mut Ui, label: &str, value: &mut bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click());
    let clicked = response.on_hover_cursor(CursorIcon::PointingHand).clicked();
    if clicked {
        *value = !*value;
    }
    let track = Rect::from_center_size(r.right_center() - vec2(18., 0.), vec2(36., 21.));
    ui.painter()
        .rect_filled(track, 11., if *value { VIOLET } else { muted(ui) });
    ui.painter().circle_filled(
        track.center() + vec2(if *value { 7.5 } else { -7.5 }, 0.),
        8.,
        C::WHITE,
    );
    ui.painter().text(
        r.left_center(),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.),
        ui.visuals().text_color(),
    );
    clicked
}
fn keycap(ui: &mut Ui, key: &str) {
    Frame::new()
        .fill(muted(ui).gamma_multiply(0.10))
        .stroke(Stroke::new(1_f32, muted(ui).gamma_multiply(0.22)))
        .corner_radius(4.)
        .inner_margin(Margin::symmetric(4, 1))
        .show(ui, |ui| {
            ui.label(Text::new(key).size(11.).color(muted(ui)));
        });
}
fn section(ui: &mut Ui, title: &str) {
    ui.add_space(9.);
    ui.label(
        Text::new(title.to_uppercase())
            .color(muted(ui))
            .strong()
            .size(11.),
    );
    ui.add_space(3.);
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
        let theme = match s.dark {
            None => ThemePreference::System,
            Some(true) => ThemePreference::Dark,
            Some(false) => ThemePreference::Light,
        };
        ctx.set_theme(theme);
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.unlocked.take().is_some() || self.preview.take().is_some() {
                self.focus = false; // Preserve the history scroll offset on return.
            } else if self.prefs {
                self.reset()
            } else {
                return Some(Action::Hide);
            }
        }
        let dark = ctx.style().visuals.dark_mode;
        let bg = if dark {
            C::from_rgb(19, 25, 35)
        } else {
            C::from_rgb(255, 255, 255)
        };
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(bg)
                    .inner_margin(Margin::symmetric(18, 13)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 6.);
                ui.style_mut().visuals.selection.bg_fill = tint(ui);
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, accent(ui));
                ui.spacing_mut().interact_size.y = 23.;
                ui.spacing_mut().button_padding = vec2(7., 4.);
                ui.style_mut().visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
                ui.style_mut().visuals.override_text_color = Some(if dark {
                    C::from_rgb(238, 237, 251)
                } else {
                    C::from_rgb(34, 36, 55)
                });
                if self.secret_view(ui) {
                    return;
                }
                if let Some(view) = &mut self.preview {
                    if view.draw(ui, &mut action) {
                        self.preview = None;
                        ctx.request_repaint();
                    }
                    return;
                }
                ui.horizontal(|ui| {
                    if self.prefs {
                        if glyph(ui, icon::ARROW_LEFT, "Retour") {
                            self.reset()
                        }
                    } else {
                        let (r, _) = ui.allocate_exact_size(vec2(31., 31.), Sense::hover());
                        ui.painter().rect_filled(r, 8., C::from_rgb(53, 60, 74));
                        ui.painter().text(
                            r.center(),
                            Align2::CENTER_CENTER,
                            icon::COPY_SIMPLE,
                            FontId::proportional(22.),
                            C::WHITE,
                        );
                    }
                    ui.label(
                        Text::new(if self.prefs { "Réglages" } else { "CyberCopy" })
                            .strong()
                            .size(17.),
                    );
                    if s.enabled && !self.prefs {
                        self.badge(ui, s);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if glyph(ui, icon::X, "Masquer") {
                            action = Some(Action::Hide)
                        }
                        if s.enabled && !self.prefs {
                            if glyph(ui, icon::GEAR_SIX, "Réglages") {
                                self.prefs = true
                            }
                            if glyph(
                                ui,
                                if s.paused { icon::PLAY } else { icon::PAUSE },
                                if s.paused { "Reprendre" } else { "Suspendre" },
                            ) {
                                s.paused = !s.paused;
                            }
                            #[cfg(target_os = "macos")]
                            if glyph(ui, icon::CAMERA, "Capturer l’écran · Ctrl + Maj + Cmd + S")
                            {
                                action = Some(Action::Screen);
                            }
                        }
                    });
                });
                ui.add_space(5.);
                if s.direct_paste && self.needs_permission && !self.demo {
                    self.permission_banner(ui);
                }
                if let Some(msg) = self.warning.clone() {
                    ui.horizontal_wrapped(|ui| {
                        if glyph(ui, icon::X, "Fermer l’avertissement") {
                            self.warning = None
                        }
                        ui.colored_label(RED, msg);
                    });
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

    fn badge(&self, ui: &mut Ui, s: &Settings) {
        let label = if self.demo {
            "Démo"
        } else if !s.recording() {
            "En pause"
        } else if self.memory {
            "Mémoire"
        } else {
            "Actif"
        };
        let color = if !s.recording() {
            C::from_rgb(214, 144, 36)
        } else if ui.visuals().dark_mode {
            C::from_rgb(68, 210, 158)
        } else {
            C::from_rgb(10, 131, 90)
        };
        let text = ui
            .painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(11.), color);
        let (rect, _) = ui.allocate_exact_size(vec2(text.size().x + 25., 20.), Sense::hover());
        ui.painter()
            .rect_filled(rect, 10., color.gamma_multiply(0.13));
        ui.painter()
            .circle_filled(rect.left_center() + vec2(9., 0.), 3., color);
        ui.painter().galley(
            rect.left_center() + vec2(16., -text.size().y / 2.),
            text,
            color,
        );
    }
    fn permission_banner(&mut self, ui: &mut Ui) {
        let mut open = false;
        Frame::new()
            .fill(tint(ui))
            .corner_radius(9.)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(Text::new(icon::INFO).color(accent(ui)).size(20.));
                    ui.vertical(|ui| {
                        ui.set_width(245.);
                        let message =
                            "Mode copie seule. Autorise l’Accessibilité pour coller directement.";
                        ui.label(Text::new(message).size(13.));
                    });
                    let button = Button::new(Text::new("Autoriser").color(C::WHITE)).fill(VIOLET);
                    open = ui.add(button).clicked();
                });
            });
        if open {
            let url =
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
            if !std::process::Command::new("/usr/bin/open")
                .arg(url)
                .status()
                .is_ok_and(|status| status.success())
            {
                self.warning = Some("Ouvre Accessibilité dans les réglages système.".into());
            }
        }
    }

    fn welcome(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        ui.add_space(23.);
        ui.label(Text::new("Retrouve tes copies").size(27.).strong());
        ui.label(Text::new("Un clic dans la barre des menus ou un raccourci suffit pour retrouver un texte ou une image.").color(muted(ui)).size(15.));
        ui.add_space(12.);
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
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(38., 38.), Sense::hover());
                ui.painter().rect_filled(r, 10., tint(ui));
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(22.),
                    accent(ui),
                );
                ui.add_space(3.);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    ui.label(Text::new(title).strong().size(15.));
                    ui.label(Text::new(detail).color(muted(ui)).size(13.));
                });
            });
            ui.add_space(13.);
        }
        ui.separator();
        if let Some(login) = &mut self.login {
            ui.checkbox(login, "Lancer CyberCopy à l’ouverture de session");
        }
        ui.add_space(6.);
        if ui
            .add_sized(
                [ui.available_width(), 40.],
                Button::new(
                    Text::new("Activer la capture")
                        .color(C::WHITE)
                        .size(15.)
                        .strong(),
                )
                .fill(VIOLET)
                .corner_radius(10.),
            )
            .clicked()
        {
            s.enabled = true;
            self.reset();
            *action = Some(Action::Start);
        }
        ui.vertical_centered(|ui| {
            if ui.button("Quitter").clicked() {
                *action = Some(Action::Quit);
            }
        });
    }

    fn settings(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        if tabs(
            ui,
            &["Général", "Capture", "Confidentialité", "Stockage"],
            &mut self.pane,
        ) {
            self.confirm = false;
        }
        let height = ui.available_height() - 44.;
        ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, false])
            .id_salt(("prefs", self.pane))
            .show(ui, |ui| {
                self.preferences(ui, s, action);
            });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Quitter CyberCopy").clicked() {
                *action = Some(Action::Quit)
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(Text::new("Retour").color(muted(ui)).size(12.));
                keycap(ui, "esc");
            });
        });
    }

    fn preferences(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        match self.pane {
            0 => {
                section(ui, "Démarrage");
                card(ui, |ui| {
                    if let Some(login) = &mut self.login {
                        if switch(ui, "Ouvrir à la connexion", login) {
                            *action = Some(Action::Login(*login));
                        }
                        ui.separator();
                    }
                    if cfg!(target_os = "macos") {
                        switch(ui, "Coller au clic ou avec Entrée", &mut s.direct_paste);
                        ui.label(
                            Text::new("Sinon, l’élément est seulement copié.")
                                .color(muted(ui))
                                .size(12.),
                        );
                    }
                });
                section(ui, "Apparence");
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Thème");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ComboBox::from_id_salt("theme")
                                .width(145.)
                                .selected_text(match s.dark {
                                    None => "Système",
                                    Some(false) => "Clair",
                                    Some(true) => "Nuit",
                                })
                                .show_ui(ui, |ui| {
                                    for (value, label) in [
                                        (None, "Système"),
                                        (Some(false), "Clair"),
                                        (Some(true), "Nuit"),
                                    ] {
                                        ui.selectable_value(&mut s.dark, value, label);
                                    }
                                });
                        });
                    });
                });
                section(ui, "Raccourci");
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Ouvrir CyberCopy");
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ComboBox::from_id_salt("shortcut")
                                .width(145.)
                                .selected_text(shortcut_label(s.shortcut))
                                .show_ui(ui, |ui| {
                                    for i in 0..3 {
                                        ui.selectable_value(&mut s.shortcut, i, shortcut_label(i));
                                    }
                                });
                        });
                    });
                });
            }
            1 => {
                #[cfg(target_os = "macos")]
                {
                    section(ui, "Capture d’écran");
                    ui.label("Ctrl + Maj + Cmd + S · Entrée pour valider · Échap pour annuler");
                    ui.label(Text::new("Les captures manuelles incluent tout ce qui est visible dans le cadre. Vérifie les informations sensibles avant de valider.").size(12.).color(muted(ui)));
                }
                section(ui, "Presse-papiers");
                card(ui, |ui| {
                    switch(ui, "Suspendre la capture", &mut s.paused);
                    switch(ui, "Textes", &mut s.texts);
                    switch(ui, "Images", &mut s.images);
                    switch(ui, "Miniatures", &mut s.thumbnails);
                });
            }
            2 => self.privacy_settings(ui, s),
            _ => {
                section(ui, "Conservation");
                ui.add(Slider::new(&mut s.days, 1..=90).text("jours"));
                ui.add(Slider::new(&mut s.count, 10..=1000).text("éléments"));
                ui.add(Slider::new(&mut s.disk_mb, 50..=1000).text("Mio"));
                let notice = "Les limites s’appliquent immédiatement. Les épingles échappent à l’expiration, mais comptent dans les quotas.";
                ui.label(Text::new(notice).size(12.).color(muted(ui)));
                let bytes = self.entries.iter().map(|e| e.size).sum::<usize>();
                let mode = if self.memory || self.demo {
                    "Mémoire seule"
                } else {
                    "Base locale chiffrée"
                };
                ui.label(format!(
                    "{} copies · {:.2} Mio · {mode}",
                    self.entries.len(),
                    bytes as f32 / MIB as f32
                ));
                ui.add_space(5.);
                if self.confirm {
                    ui.label("Supprimer aussi toutes les épingles ?");
                    ui.horizontal(|ui| {
                        if ui.button(Text::new("Tout effacer").color(RED)).clicked() {
                            *action = Some(Action::Send(Command::Remove(None)));
                            self.confirm = false;
                        }
                        if ui.button("Annuler").clicked() {
                            self.confirm = false;
                        }
                    });
                } else if ui
                    .button(Text::new("Vider l’historique…").color(RED))
                    .clicked()
                {
                    self.confirm = true;
                }
            }
        }
    }
    fn history(&mut self, ui: &mut Ui, s: &Settings, action: &mut Option<Action>) {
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
        let txt = muted(ui);
        Frame::new()
            .fill(inset(ui))
            .stroke(Stroke::new(1_f32, accent(ui).gamma_multiply(0.75)))
            .corner_radius(10.)
            .inner_margin(Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(Text::new(icon::MAGNIFYING_GLASS).size(19.).color(txt));
                    let edit = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .id_salt("query")
                            .font(FontId::proportional(15.))
                            .frame(false)
                            .desired_width(ui.available_width() - 44.)
                            .hint_text("Rechercher dans les copies…"),
                    );
                    keycap(ui, &format!("{} F", icon::COMMAND));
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
                });
            });
        let labels = ["Tout", "Textes", "Images", "Épinglés", "Secrets"];
        if tabs(
            ui,
            &labels[..if s.show_masked { 5 } else { 4 }],
            &mut self.category,
        ) {
            reset_scroll = true;
            self.selected = 0;
        }
        if self.category == 4 && !s.show_masked {
            self.category = 0;
        }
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
        let height = (ui.available_height() - 34.).max(40.);
        ui.allocate_ui(vec2(ui.available_width(), height), |ui| {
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
                        .color(accent(ui)),
                    );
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
                    ui.label(Text::new(title).strong().size(16.));
                    ui.label(Text::new(detail).color(txt));
                });
                return;
            }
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
            scroll.show_rows(ui, 52., count, |ui, range| {
                for i in range {
                    self.row(ui, &items[i], i, s, action);
                }
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                Text::new(format!(
                    "{count} élément{}",
                    if count > 1 { "s" } else { "" }
                ))
                .color(txt)
                .size(12.),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (key, label) in [
                    ("esc", "Fermer"),
                    (
                        icon::ARROW_ELBOW_DOWN_LEFT,
                        if cfg!(target_os = "macos")
                            && s.direct_paste
                            && !self.demo
                            && !self.needs_permission
                        {
                            "Coller"
                        } else {
                            "Copier"
                        },
                    ),
                    (icon::ARROWS_DOWN_UP, "Naviguer"),
                ] {
                    ui.label(Text::new(label).size(11.5).color(txt));
                    keycap(ui, key);
                }
            });
        });
    }

    fn row(&mut self, ui: &mut Ui, e: &Entry, i: usize, s: &Settings, action: &mut Option<Action>) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
        let hovered = ui.rect_contains_pointer(r);
        let is_image = e.thumb.is_some();
        let protected = e.secret.is_some();
        let controls = if is_image || protected { 89. } else { 61. };
        let hit = ui
            .interact(
                Rect::from_min_max(r.min, r.max - vec2(controls, 0.)),
                ui.id().with(("row", e.id)),
                Sense::click(),
            )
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
        let p = ui.painter();
        let dark = ui.visuals().dark_mode;
        if self.selected == i || hovered {
            p.rect_filled(
                r,
                10.,
                if self.selected == i {
                    tint(ui)
                } else {
                    muted(ui).gamma_multiply(0.09)
                },
            );
        }
        if self.selected == i {
            p.rect_stroke(
                r,
                10.,
                Stroke::new(1.0_f32, accent(ui).gamma_multiply(0.55)),
                StrokeKind::Inside,
            );
        }
        let link = e.title.starts_with("https://") || e.title.starts_with("http://");
        let (symbol, ink) = if protected {
            (
                icon::LOCK_KEY,
                if dark {
                    C::from_rgb(255, 195, 103)
                } else {
                    C::from_rgb(162, 91, 9)
                },
            )
        } else if link {
            (
                icon::LINK,
                if dark {
                    C::from_rgb(74, 214, 199)
                } else {
                    C::from_rgb(7, 128, 121)
                },
            )
        } else if e.thumb.is_some() {
            (icon::IMAGE, accent(ui))
        } else if e.source.contains("Terminal") {
            (icon::TERMINAL_WINDOW, muted(ui))
        } else {
            (icon::TEXT_T, accent(ui))
        };
        let center = r.left_center() + vec2(27., 0.);
        if s.thumbnails
            && let Some(bytes) = &e.thumb
            && let Some(texture) = self.texture(ui.ctx(), e.id, bytes)
        {
            let size = texture.size_vec2();
            let scale = (40. / size.x).min(36. / size.y);
            p.image(
                texture.id(),
                Rect::from_center_size(center, size * scale),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                C::WHITE,
            );
        } else {
            p.rect_filled(
                Rect::from_center_size(center, vec2(33., 33.)),
                8.,
                ink.gamma_multiply(0.12),
            );
            p.text(
                center,
                Align2::CENTER_CENTER,
                symbol,
                FontId::proportional(19.),
                ink,
            );
        }
        let mut job = text::LayoutJob::simple_singleline(
            e.secret
                .as_ref()
                .map(|kind| format!("••••••••   {kind}"))
                .unwrap_or_else(|| e.title.clone()),
            FontId::proportional(14.5),
            ui.visuals().text_color(),
        );
        job.wrap.max_width = r.width() - controls - 57.;
        job.wrap.max_rows = 1;
        let title = p.layout_job(job);
        p.galley(r.min + vec2(55., 7.), title, C::WHITE);
        let mut detail = text::LayoutJob::simple_singleline(
            format!("{} · {}", age(e.date), e.source),
            FontId::proportional(12.),
            muted(ui),
        );
        detail.wrap.max_rows = 1;
        detail.wrap.max_width = r.width() - controls - 57.;
        p.galley(r.min + vec2(55., 28.), p.layout_job(detail), muted(ui));
        if is_image || protected {
            let motion = e.format != crate::history::Format::Png;
            let center = r.right_center() - vec2(18., 0.);
            let eye = ui
                .interact(
                    Rect::from_center_size(center, vec2(28., 36.)),
                    ui.id().with(("preview", e.id)),
                    Sense::click(),
                )
                .on_hover_text(if protected {
                    "Afficher 15 s après authentification"
                } else if motion {
                    "Lire dans Coup d’œil"
                } else {
                    "Voir l’image sans la coller"
                })
                .on_hover_cursor(CursorIcon::PointingHand);
            if eye.hovered() {
                p.rect_filled(
                    Rect::from_center_size(center, vec2(27., 27.)),
                    8.,
                    accent(ui).gamma_multiply(0.12),
                );
            }
            p.text(
                center,
                Align2::CENTER_CENTER,
                if motion { icon::PLAY_CIRCLE } else { icon::EYE },
                FontId::proportional(19.),
                accent(ui),
            );
            if eye.clicked() {
                *action = Some(if protected {
                    Action::Authenticate(e.id, Purpose::View)
                } else {
                    if motion {
                        Action::Send(Command::Preview(e.id))
                    } else {
                        Action::Send(self.open_preview(e))
                    }
                });
            }
        }
        for (j, glyph, tip) in [
            (
                0,
                icon::PUSH_PIN,
                if e.pinned {
                    "Désépingler"
                } else {
                    "Épingler"
                },
            ),
            (1, icon::TRASH, "Supprimer"),
        ] {
            if !hovered && self.selected != i && !(e.pinned && j == 0) {
                continue;
            }
            let c = r.right_center() - vec2(controls - 15. - j as f32 * 28., 0.);
            let resp = ui
                .interact(
                    Rect::from_center_size(c, vec2(27., 32.)),
                    ui.id().with((e.id, j)),
                    Sense::click(),
                )
                .on_hover_text(tip)
                .on_hover_cursor(CursorIcon::PointingHand);
            let col = match (j, resp.hovered()) {
                (1, true) => RED,
                (0, _) if e.pinned || resp.hovered() => accent(ui),
                _ => muted(ui),
            };
            p.text(
                c,
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(17.),
                col,
            );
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

    fn frame(
        ctx: &Context,
        popup: &mut Popup,
        s: &mut Settings,
        events: Vec<Event>,
    ) -> Option<Action> {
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

    fn click(ctx: &Context, popup: &mut Popup, s: &mut Settings, pos: Pos2) -> Option<Action> {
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
            click(&ctx, &mut popup, &mut s, pos2(200., 410.)),
            Some(Action::Start)
        ));
        assert!(s.recording());
    }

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
        assert!(matches!(click(&ctx, &mut popup, &mut s, pos2(406.,162.)),
            Some(Action::Authenticate(i, Purpose::View)) if i == id));
        assert!(matches!(click(&ctx, &mut popup, &mut s, pos2(120.,162.)),
            Some(Action::Authenticate(i, Purpose::Paste)) if i == id));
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
        click(&ctx, &mut popup, &mut s, pos2(220., 118.));
        frame(&ctx, &mut popup, &mut s, vec![]);
        frame(&ctx, &mut popup, &mut s, vec![Event::Text("640".into())]);
        frame(&ctx, &mut popup, &mut s, vec![]);
        let Some(Action::Send(Command::Preview(id))) =
            click(&ctx, &mut popup, &mut s, pos2(406., 162.))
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
            matches!(click(&ctx,&mut popup,&mut s,pos2(150.,162.)), Some(Action::Send(Command::Restore(clicked))) if clicked==id)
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
        click(&ctx, &mut popup, &mut s, pos2(220., 118.));
        assert_eq!(popup.category, 2);
        frame(&ctx, &mut popup, &mut s, vec![]);
        let Some(Action::Send(Command::Restore(id))) =
            click(&ctx, &mut popup, &mut s, pos2(150., 160.))
        else {
            panic!("image not selected")
        };
        assert!(matches!(h.get(id)?, Clip::Image(_)));
        click(&ctx, &mut popup, &mut s, pos2(342., 28.));
        assert!(s.paused);
        click(&ctx, &mut popup, &mut s, pos2(376., 27.));
        assert!(popup.prefs);
        Ok(())
    }
}
