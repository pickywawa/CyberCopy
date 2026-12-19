use super::*;

pub(crate) const FOOT: f32 = 49.;

pub(crate) fn section(ui: &mut Ui, title: &str) {
    let p = pal(ui);
    ui.horizontal(|ui| {
        ui.add_space(2.);
        ui.label(
            Text::new(title.to_uppercase())
                .size(11.)
                .color(p.muted)
                .extra_letter_spacing(0.7),
        );
    });
    ui.add_space(6.);
}

pub(crate) fn card<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
    let p = pal(ui);
    Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1_f32, p.card_line))
        .corner_radius(10.)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.;
            content(ui)
        })
}

pub(crate) fn divider(ui: &mut Ui) {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
    ui.painter().rect_filled(r, 0., p.card_line);
}

fn paint_switch(ui: &Ui, center: Pos2, on: bool) {
    let p = pal(ui);
    let track = Rect::from_center_size(center, vec2(38., 22.));
    ui.painter()
        .rect_filled(track, 11., if on { p.accent } else { p.track });
    ui.painter()
        .circle_filled(center + vec2(if on { 8. } else { -8. }, 0.), 8., C::WHITE);
}

/// A card row with a title, an optional detail line and a switch; the whole
/// row toggles. Returns true when the value changed.
pub(crate) fn switch_row(ui: &mut Ui, title: &str, detail: Option<&str>, value: &mut bool) -> bool {
    let p = pal(ui);
    let width = ui.available_width();
    let text_w = width - 24. - 38. - 12.;
    let t = ui
        .painter()
        .layout(title.into(), FontId::proportional(13.), p.text, text_w);
    let d = detail.map(|d| {
        ui.painter()
            .layout(d.into(), FontId::proportional(11.), p.muted, text_w)
    });
    let h = t.size().y + d.as_ref().map_or(0., |d| d.size().y + 3.);
    let (r, resp) = ui.allocate_exact_size(vec2(width, h + 22.), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let top = r.top() + 11.;
    let th = t.size().y;
    ui.painter().galley(pos2(r.left() + 12., top), t, p.text);
    if let Some(d) = d {
        ui.painter()
            .galley(pos2(r.left() + 12., top + th + 3.), d, p.muted);
    }
    let changed = resp.clicked();
    if changed {
        *value = !*value;
    }
    paint_switch(ui, pos2(r.right() - 31., r.center().y), *value);
    changed
}

/// A one-line text input with the accent border and halo while focused.
pub(crate) fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let p = pal(ui);
    let (r, _) = ui.allocate_exact_size(vec2(width, 34.), Sense::hover());
    let id = ui.make_persistent_id(("field", hint));
    let focused = ui.memory(|m| m.has_focus(id));
    if focused {
        ui.painter()
            .rect_stroke(r, 8., Stroke::new(3_f32, p.halo), StrokeKind::Outside);
    }
    ui.painter().rect(
        r,
        8.,
        p.inset,
        Stroke::new(1_f32, if focused { p.accent } else { p.edge }),
        StrokeKind::Inside,
    );
    let inner = Rect::from_min_max(
        pos2(r.left() + 10., r.center().y - 9.),
        pos2(r.right() - 10., r.center().y + 9.),
    );
    ui.new_child(UiBuilder::new().max_rect(inner)).add(
        TextEdit::singleline(text)
            .id(id)
            .frame(false)
            .margin(Margin::ZERO)
            .font(FontId::proportional(13.))
            .text_color(p.text)
            .desired_width(inner.width())
            .hint_text(Text::new(hint).color(p.muted)),
    )
}

/// A slider in the style of a native range input. Returns true on change.
fn range(ui: &mut Ui, value: &mut u32, min: u32, max: u32, step: u32, width: f32) -> bool {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(width, 22.), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let left = r.left() + 8.;
    let span = (r.width() - 16.).max(1.);
    let mut changed = false;
    if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let t = ((pos.x - left) / span).clamp(0., 1.);
        let raw = min as f32 + t * (max - min) as f32;
        let next = ((raw / step as f32).round() as u32 * step).clamp(min, max);
        if next != *value {
            *value = next;
            changed = true;
        }
    }
    let t = ((*value).clamp(min, max) - min) as f32 / (max - min).max(1) as f32;
    let knob = pos2(left + t * span, r.center().y);
    let rail = Rect::from_min_max(
        pos2(left, r.center().y - 2.),
        pos2(left + span, r.center().y + 2.),
    );
    ui.painter().rect_filled(rail, 2., p.track);
    ui.painter()
        .rect_filled(rail.with_max_x(knob.x), 2., p.accent);
    ui.painter()
        .circle(knob, 8., C::WHITE, Stroke::new(1_f32, p.edge));
    changed
}

/// Keycap glyphs for a shortcut label such as "Ctrl + Maj + Cmd + V".
fn shortcut_keys(label: &str) -> Vec<String> {
    label
        .split(" + ")
        .map(|k| {
            if !cfg!(target_os = "macos") {
                return k.to_owned();
            }
            match k {
                "Ctrl" => icon::CONTROL.to_owned(),
                "Maj" => icon::ARROW_FAT_UP.to_owned(),
                "Cmd" => icon::COMMAND.to_owned(),
                "Option" => icon::OPTION.to_owned(),
                other => other.to_owned(),
            }
        })
        .collect()
}

fn swatch(ui: &Ui, r: Rect, t: Option<&th::Theme>) {
    let painter = ui.painter();
    let line = C::from_rgba_unmultiplied(127, 127, 127, 89);
    match t {
        Some(t) => {
            painter.rect_filled(r, 5., t.background);
            painter.circle_filled(r.max - vec2(6.5, 6.5), 3.5, t.accent);
        }
        None => {
            // System: half Nuit, half Clair.
            let all = th::builtins();
            painter.rect_filled(r, 5., all[5].background);
            painter.rect_filled(
                r.with_max_x(r.center().x),
                CornerRadius {
                    nw: 5,
                    sw: 5,
                    ne: 0,
                    se: 0,
                },
                all[0].background,
            );
            painter.circle_filled(r.max - vec2(6.5, 6.5), 3.5, all[0].accent);
        }
    }
    painter.rect_stroke(r, 5., Stroke::new(1_f32, line), StrokeKind::Inside);
}

/// One entry of the theme menu. Returns true when clicked.
fn theme_item(ui: &mut Ui, t: Option<&th::Theme>, name: &str, kind: &str, on: bool) -> bool {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if on {
        ui.painter().rect_filled(r, 7., p.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 7., p.card_line);
    }
    swatch(
        ui,
        Rect::from_min_size(pos2(r.left() + 6., r.center().y - 10.), vec2(20., 20.)),
        t,
    );
    ui.painter().text(
        pos2(r.left() + 36., r.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(13.),
        p.text,
    );
    let mut right = r.right() - 8.;
    if on {
        ui.painter().text(
            pos2(right, r.center().y),
            Align2::RIGHT_CENTER,
            icon::CHECK,
            FontId::proportional(13.),
            p.accent_text,
        );
        right -= 20.;
    }
    ui.painter().text(
        pos2(right, r.center().y),
        Align2::RIGHT_CENTER,
        kind,
        FontId::proportional(11.),
        p.muted,
    );
    resp.clicked()
}

fn menu_action(ui: &mut Ui, g: &str, label: &str, color: C) -> bool {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.hovered() {
        ui.painter().rect_filled(r, 7., p.card_line);
    }
    ui.painter().text(
        pos2(r.left() + 15., r.center().y),
        Align2::CENTER_CENTER,
        g,
        FontId::proportional(14.),
        color,
    );
    ui.painter().text(
        pos2(r.left() + 30., r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.),
        color,
    );
    resp.clicked()
}

fn menu_frame(ui: &Ui) -> Frame {
    let p = pal(ui);
    Frame::new()
        .fill(if p.dark { p.card } else { p.panel })
        .stroke(Stroke::new(1_f32, p.edge))
        .corner_radius(10.)
        .inner_margin(Margin::same(4))
        .shadow(Shadow {
            offset: [0, 16],
            blur: 40,
            spread: 0,
            color: p.shadow,
        })
}

fn label_pair(ui: &mut Ui, r: Rect, title: &str, detail: Option<text::LayoutJob>) {
    let p = pal(ui);
    let t = ui
        .painter()
        .layout_no_wrap(title.into(), FontId::proportional(13.), p.text);
    match detail {
        None => {
            ui.painter().galley(
                pos2(r.left() + 12., r.center().y - t.size().y / 2.),
                t,
                p.text,
            );
        }
        Some(job) => {
            let d = ui.painter().layout_job(job);
            let h = t.size().y + 2. + d.size().y;
            let top = r.center().y - h / 2.;
            let th = t.size().y;
            ui.painter().galley(pos2(r.left() + 12., top), t, p.text);
            ui.painter()
                .galley(pos2(r.left() + 12., top + th + 2.), d, p.muted);
        }
    }
}

impl Popup {
    pub(super) fn settings(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        if segmented(
            ui,
            &["Général", "Capture", "Confidentialité", "Stockage"],
            &mut self.pane,
            false,
        ) {
            self.confirm = false;
        }
        ui.add_space(12.);
        let top = ui.cursor().top();
        let bottom = ui.max_rect().bottom() - FOOT;
        let list = Rect::from_min_max(
            pos2(ui.max_rect().left(), top),
            pos2(ui.max_rect().right() + 10., bottom),
        );
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ui.spacing_mut().scroll.bar_width = 6.;
            ui.spacing_mut().scroll.floating_allocated_width = 0.;
            ScrollArea::vertical()
                .max_height(list.height())
                .auto_shrink(false)
                .id_salt(("prefs", self.pane))
                .show(ui, |ui| {
                    ui.set_width(list.width() - 10.);
                    ui.spacing_mut().item_spacing.y = 0.;
                    self.preferences(ui, s, action);
                    ui.add_space(14.);
                });
        });
        footer(ui, FOOT, |ui| {
            ui.add_space(-10.);
            if button(
                ui,
                &format!("{}  Quitter CyberCopy", icon::POWER),
                Btn::Ghost,
                28.,
            )
            .clicked()
            {
                *action = Some(Action::Quit)
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(Text::new("Retour").color(p.muted).size(11.));
                ui.add_space(-3.);
                keycap(ui, "esc", true);
            });
        });
    }

    fn preferences(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        match self.pane {
            0 => self.general(ui, s, action),
            1 => self.capture(ui, s),
            2 => self.privacy_settings(ui, s),
            _ => self.storage(ui, s, action),
        }
    }

    fn general(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        if cfg!(target_os = "macos") && self.needs_permission && !self.demo {
            notice(ui, p.notice, p.notice_line, |ui| {
                ui.horizontal_top(|ui| {
                    ui.label(Text::new(icon::INFO).color(p.accent_text).size(16.));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 8.;
                        ui.label(Text::new("Accessibilité non autorisée").size(13.).color(p.text));
                        ui.add(
                            Label::new(
                                Text::new("CyberCopy copie seulement. Pour coller directement, autorise-le dans Réglages Système › Confidentialité et sécurité › Accessibilité.")
                                    .size(12.)
                                    .color(p.text2),
                            )
                            .wrap(),
                        );
                        if button(ui, "Ouvrir Réglages Système", Btn::Primary, 28.).clicked() {
                            *action = Some(Action::Permission(Permission::Accessibility));
                        }
                    });
                });
            });
            ui.add_space(14.);
        }
        section(ui, "Démarrage");
        card(ui, |ui| {
            let mut first = true;
            if let Some(login) = &mut self.login {
                if switch_row(ui, "Ouvrir à la connexion", None, login) {
                    *action = Some(Action::Login(*login));
                }
                first = false;
            }
            if cfg!(target_os = "macos") {
                if !first {
                    divider(ui);
                }
                switch_row(
                    ui,
                    "Coller au clic ou avec Entrée",
                    Some("Sinon, l’élément est seulement copié."),
                    &mut s.direct_paste,
                );
            }
        });
        ui.add_space(14.);
        section(ui, "Apparence");
        card(ui, |ui| self.theme_row(ui, s, action));
        if self.draft.is_some() {
            ui.add_space(14.);
            self.theme_editor(ui, s);
        }
        ui.add_space(14.);
        section(ui, "Raccourci");
        card(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.), Sense::hover());
            label_pair(ui, r, "Ouvrir CyberCopy", None);
            let mut row = ui.new_child(
                UiBuilder::new()
                    .max_rect(r.shrink2(vec2(12., 0.)))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            row.spacing_mut().item_spacing.x = 4.;
            let resp = button(&mut row, "Modifier", Btn::Outline, 28.);
            row.add_space(4.);
            for key in shortcut_keys(shortcut_label(s.shortcut)).iter().rev() {
                let galley =
                    row.painter()
                        .layout_no_wrap(key.clone(), FontId::monospace(12.), p.text);
                let (k, _) = row.allocate_exact_size(galley.size() + vec2(12., 5.), Sense::hover());
                row.painter().rect(
                    k,
                    5.,
                    p.inset,
                    Stroke::new(1_f32, p.edge),
                    StrokeKind::Inside,
                );
                row.painter().galley(k.min + vec2(6., 2.5), galley, p.text);
            }
            egui::Popup::menu(&resp)
                .align(RectAlign::BOTTOM_END)
                .gap(6.)
                .width(220.)
                .frame(menu_frame(ui))
                .show(|ui| {
                    for i in 0..3 {
                        if theme_item_text(ui, shortcut_label(i), s.shortcut == i) {
                            s.shortcut = i;
                            ui.close();
                        }
                    }
                });
        });
    }

    fn theme_row(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        let themes = th::all(&s.themes);
        let current = th::resolve(ui.ctx(), s.theme.as_deref(), s.dark, &s.themes);
        let system = s.theme.is_none() && s.dark.is_none();
        let shown = self.draft.as_ref().unwrap_or(&current);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
        let mut detail = text::LayoutJob::default();
        detail.append(
            &themes.len().to_string(),
            0.,
            TextFormat::simple(FontId::monospace(11.), p.muted),
        );
        detail.append(
            " installés",
            0.,
            TextFormat::simple(FontId::proportional(11.), p.muted),
        );
        label_pair(ui, r, "Thème", Some(detail));
        let dd = Rect::from_min_size(
            pos2(r.right() - 12. - 168., r.center().y - 17.),
            vec2(168., 34.),
        );
        let resp = ui
            .interact(dd, ui.id().with("theme-menu"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        if std::mem::take(&mut self.open_theme_menu) {
            egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&resp));
        }
        let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        if open {
            ui.painter()
                .rect_stroke(dd, 8., Stroke::new(3_f32, p.halo), StrokeKind::Outside);
        }
        ui.painter().rect(
            dd,
            8.,
            p.inset,
            Stroke::new(1_f32, if open { p.accent } else { p.edge }),
            StrokeKind::Inside,
        );
        let name = if system && self.draft.is_none() {
            "Système".to_owned()
        } else {
            shown.name.clone()
        };
        swatch(
            ui,
            Rect::from_min_size(pos2(dd.left() + 6., dd.center().y - 10.), vec2(20., 20.)),
            (!system || self.draft.is_some()).then_some(shown),
        );
        ui.painter().text(
            pos2(dd.left() + 34., dd.center().y),
            Align2::LEFT_CENTER,
            &name,
            FontId::proportional(13.),
            p.text,
        );
        ui.painter().text(
            pos2(dd.right() - 14., dd.center().y),
            Align2::CENTER_CENTER,
            if open {
                icon::CARET_UP
            } else {
                icon::CARET_DOWN
            },
            FontId::proportional(13.),
            p.muted,
        );
        egui::Popup::from_toggle_button_response(&resp)
            .align(RectAlign::TOP_END)
            .align_alternatives(&[RectAlign::BOTTOM_END])
            .gap(6.)
            .width(220.)
            .frame(menu_frame(ui))
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                ScrollArea::vertical()
                    .max_height(196.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        if theme_item(ui, None, "Système", "auto", system) {
                            s.theme = None;
                            s.dark = None;
                            self.draft = None;
                            ui.close();
                        }
                        for t in &themes {
                            let kind = if !th::is_builtin(&t.name) {
                                "perso"
                            } else if t.dark {
                                "sombre"
                            } else {
                                "clair"
                            };
                            let on = !system && t.name == current.name;
                            if theme_item(ui, Some(t), &t.name, kind, on) {
                                s.theme = Some(t.name.clone());
                                s.dark = None;
                                self.draft = None;
                                ui.close();
                            }
                        }
                    });
                ui.add_space(3.);
                let (line, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 1.), Sense::hover());
                ui.painter()
                    .rect_filled(line.shrink2(vec2(4., 0.)), 0., p.border);
                ui.add_space(3.);
                if menu_action(ui, icon::PLUS, "Nouveau thème…", p.text2) {
                    let mut draft = current.clone();
                    let mut n = 1;
                    draft.name = "Mon thème".into();
                    while themes.iter().any(|t| t.name == draft.name) {
                        n += 1;
                        draft.name = format!("Mon thème {n}");
                    }
                    self.draft = Some(draft);
                    ui.close();
                }
                if menu_action(
                    ui,
                    icon::UPLOAD_SIMPLE,
                    "Importer un thème (.json)…",
                    p.text2,
                ) {
                    *action = Some(Action::ImportTheme);
                    ui.close();
                }
                if menu_action(
                    ui,
                    icon::DOWNLOAD_SIMPLE,
                    &format!("Exporter « {} »", current.name),
                    p.text2,
                ) {
                    *action = Some(Action::ExportTheme(current.clone()));
                    ui.close();
                }
                if !th::is_builtin(&current.name)
                    && !system
                    && menu_action(
                        ui,
                        icon::TRASH,
                        &format!("Supprimer « {} »", current.name),
                        p.danger,
                    )
                {
                    s.themes.retain(|t| t.name != current.name);
                    s.theme = None;
                    ui.close();
                }
            });
    }

    fn theme_editor(&mut self, ui: &mut Ui, s: &mut Settings) {
        let p = pal(ui);
        let Some(draft) = &mut self.draft else { return };
        section(ui, "Nouveau thème");
        let mut save = false;
        let mut cancel = false;
        card(ui, |ui| {
            Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(8., 10.);
                let w = ui.available_width();
                field(ui, &mut draft.name, "Nom du thème", w);
                let mut kind = usize::from(!draft.dark);
                if segmented(ui, &["Sombre", "Clair"], &mut kind, true) {
                    draft.dark = kind == 0;
                }
                for (label, color) in [
                    ("Fond", &mut draft.background),
                    ("Surface", &mut draft.surface),
                    ("Accent", &mut draft.accent),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(Text::new(label).size(13.).color(p.text));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            color_picker::color_edit_button_srgba(
                                ui,
                                color,
                                color_picker::Alpha::Opaque,
                            );
                            ui.label(
                                Text::new(format!(
                                    "#{:02x}{:02x}{:02x}",
                                    color.r(),
                                    color.g(),
                                    color.b()
                                ))
                                .family(FontFamily::Monospace)
                                .size(12.)
                                .color(p.text3),
                            );
                        });
                    });
                }
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        save = button(ui, "Enregistrer", Btn::Primary, 30.).clicked();
                        cancel = button(ui, "Annuler", Btn::Outline, 30.).clicked();
                    });
                });
            });
        });
        if cancel {
            self.draft = None;
        } else if save {
            let mut theme = draft.clone();
            theme.name = theme.name.trim().chars().take(32).collect();
            if theme.name.is_empty() {
                theme.name = "Mon thème".into();
            }
            if th::is_builtin(&theme.name) {
                theme.name.push_str(" (perso)");
            }
            s.themes.retain(|t| t.name != theme.name);
            s.theme = Some(theme.name.clone());
            s.dark = None;
            s.themes.push(theme);
            self.draft = None;
        }
    }

    fn capture(&mut self, ui: &mut Ui, s: &mut Settings) {
        let p = pal(ui);
        card(ui, |ui| {
            switch_row(
                ui,
                "Suspendre la capture",
                Some("Rien n’est enregistré tant que c’est activé."),
                &mut s.paused,
            );
        });
        ui.add_space(14.);
        section(ui, "Contenus enregistrés");
        let w = (ui.available_width() - 16.) / 3.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.;
            for (label, value) in [
                ("Textes", &mut s.texts),
                ("Images", &mut s.images),
                ("Miniatures", &mut s.thumbnails),
            ] {
                let (r, resp) = ui.allocate_exact_size(vec2(w, 56.), Sense::click());
                if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    *value = !*value;
                }
                let on = *value;
                let (fill, line, color) = if on {
                    (p.selected, p.selected_line, p.text)
                } else {
                    (p.card, p.card_line, p.muted)
                };
                ui.painter()
                    .rect(r, 10., fill, Stroke::new(1_f32, line), StrokeKind::Inside);
                ui.painter().text(
                    pos2(r.left() + 12., r.center().y - 8.),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(13.),
                    color,
                );
                ui.painter().text(
                    pos2(r.left() + 12., r.center().y + 9.),
                    Align2::LEFT_CENTER,
                    if on { "Activé" } else { "Désactivé" },
                    FontId::proportional(11.),
                    color.gamma_multiply(0.8),
                );
            }
        });
        {
            #[cfg(target_os = "macos")]
            {
                ui.add_space(14.);
                self.excluded_apps(ui, s);
            }
            ui.add_space(14.);
            section(ui, "Capture d’écran");
            card(ui, |ui| {
                Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        for k in crate::screen::shortcut_keys() {
                            keycap(ui, &shortcut_keys(k)[0], true);
                        }
                        ui.label(Text::new("  Entrée pour valider · Échap pour annuler").size(12.).color(p.text3));
                    });
                    ui.add(
                        Label::new(
                            Text::new("Les captures manuelles incluent tout ce qui est visible dans le cadre. Vérifie les informations sensibles avant de valider.")
                                .size(11.)
                                .color(p.muted),
                        )
                        .wrap(),
                    );
                });
            });
        }
    }

    fn storage(&mut self, ui: &mut Ui, s: &mut Settings, action: &mut Option<Action>) {
        let p = pal(ui);
        let bytes = self.entries.iter().map(|e| e.size).sum::<usize>();
        let used = bytes as f32 / crate::history::MIB as f32;
        let memory = self.memory || self.demo;
        card(ui, |ui| {
            Frame::new()
                .inner_margin(Margin::symmetric(12, 14))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = vec2(8., 10.);
                    ui.horizontal(|ui| {
                        ui.label(
                            Text::new(format!("{used:.2} Mio").replace('.', ","))
                                .family(FontFamily::Monospace)
                                .size(22.)
                                .strong()
                                .color(p.text),
                        );
                        ui.label(
                            Text::new(format!("sur {} Mio", s.disk_mb))
                                .size(12.)
                                .color(p.muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let n = self.entries.len();
                            ui.label(
                                Text::new(format!("{n} copie{}", if n > 1 { "s" } else { "" }))
                                    .family(FontFamily::Monospace)
                                    .size(12.)
                                    .color(p.text3),
                            );
                        });
                    });
                    let (bar, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
                    ui.painter().rect_filled(bar, 3., p.inset);
                    let share = (used / s.disk_mb.max(1) as f32).clamp(0., 1.);
                    ui.painter().rect_filled(
                        bar.with_max_x(bar.left() + (bar.width() * share).max(4.)),
                        3.,
                        p.accent,
                    );
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.;
                        ui.label(
                            Text::new(if memory {
                                icon::MEMORY
                            } else {
                                icon::LOCK_SIMPLE
                            })
                            .size(12.)
                            .color(p.success),
                        );
                        ui.label(
                            Text::new(if memory {
                                "Mémoire seule"
                            } else {
                                "Base locale chiffrée"
                            })
                            .size(11.)
                            .color(p.muted),
                        );
                    });
                });
        });
        ui.add_space(14.);
        section(ui, "Conservation");
        card(ui, |ui| {
            let rows: [(&str, &mut u32, u32, u32, u32, &str); 3] = [
                ("Durée", &mut s.days, 1, 90, 1, "jours"),
                ("Éléments", &mut s.count, 10, 1000, 10, "max"),
                ("Taille", &mut s.disk_mb, 50, 1000, 50, "Mio"),
            ];
            for (i, (label, value, min, max, step, unit)) in rows.into_iter().enumerate() {
                if i > 0 {
                    divider(ui);
                }
                Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 10.;
                        ui.allocate_ui_with_layout(
                            vec2(92., 22.),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.set_min_width(92.);
                                ui.label(Text::new(label).size(13.).color(p.text));
                            },
                        );
                        let w = ui.available_width() - 84.;
                        range(ui, value, min, max, step, w);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.;
                            ui.label(
                                Text::new(unit)
                                    .family(FontFamily::Monospace)
                                    .size(12.)
                                    .color(p.text),
                            );
                            let galley = ui.painter().layout_no_wrap(
                                value.to_string(),
                                FontId::monospace(12.),
                                p.text,
                            );
                            let (k, _) = ui
                                .allocate_exact_size(galley.size() + vec2(12., 5.), Sense::hover());
                            ui.painter().rect(
                                k,
                                5.,
                                p.inset,
                                Stroke::new(1_f32, p.edge),
                                StrokeKind::Inside,
                            );
                            ui.painter().galley(k.min + vec2(6., 2.5), galley, p.text);
                        });
                    });
                });
            }
        });
        ui.add_space(6.);
        ui.horizontal(|ui| {
            ui.add_space(2.);
            ui.add(
                Label::new(
                    Text::new("Les limites s’appliquent tout de suite. Les épingles échappent à l’expiration, mais comptent dans les quotas.")
                        .size(11.)
                        .color(p.muted),
                )
                .wrap(),
            );
        });
        ui.add_space(14.);
        Frame::new()
            .fill(p.danger_bg)
            .stroke(Stroke::new(1_f32, p.danger_line))
            .corner_radius(10.)
            .inner_margin(Margin::symmetric(12, 11))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        let (title, detail) = if self.confirm {
                            ("Tout supprimer ?", "Les épingles seront aussi effacées.")
                        } else {
                            (
                                "Vider l’historique",
                                "Supprime toutes les copies, épingles comprises.",
                            )
                        };
                        ui.label(Text::new(title).size(13.).color(p.text));
                        ui.label(Text::new(detail).size(11.).color(p.danger_detail));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.confirm {
                            if button(ui, "Tout effacer", Btn::DangerFill, 30.).clicked() {
                                *action = Some(Action::Send(Command::Remove(None)));
                                self.confirm = false;
                            }
                            if button(ui, "Annuler", Btn::Outline, 30.).clicked() {
                                self.confirm = false;
                            }
                        } else if button(ui, "Vider…", Btn::Danger, 30.).clicked() {
                            self.confirm = true;
                        }
                    });
                });
            });
    }
}

fn theme_item_text(ui: &mut Ui, label: &str, on: bool) -> bool {
    let p = pal(ui);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if on {
        ui.painter().rect_filled(r, 7., p.selected);
    } else if resp.hovered() {
        ui.painter().rect_filled(r, 7., p.card_line);
    }
    ui.painter().text(
        pos2(r.left() + 10., r.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        p.text,
    );
    if on {
        ui.painter().text(
            pos2(r.right() - 8., r.center().y),
            Align2::RIGHT_CENTER,
            icon::CHECK,
            FontId::proportional(13.),
            p.accent_text,
        );
    }
    resp.clicked()
}
