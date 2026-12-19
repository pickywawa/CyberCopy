use super::settings_view::{card, divider, switch_row};
#[cfg(target_os = "macos")]
use super::settings_view::{field, section};
use super::*;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub(super) struct Unlocked {
    pub id: i64,
    text: Zeroizing<String>,
    until: Instant,
}

impl Popup {
    pub fn reveal(&mut self, id: i64, text: Zeroizing<String>) {
        if self
            .entries
            .iter()
            .any(|e| e.id == id && e.secret.is_some())
        {
            self.unlocked = Some(Unlocked {
                id,
                text,
                until: Instant::now() + Duration::from_secs(15),
            });
        }
    }

    pub(super) fn secret_view(&mut self, ui: &mut Ui) -> bool {
        let p = pal(ui);
        if self.authenticating {
            ui.add_space(190.);
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                ui.spinner();
                ui.label(
                    Text::new("Vérification de l’identité…")
                        .size(14.)
                        .color(p.text),
                );
                ui.label(
                    Text::new("Le contenu reste masqué pendant la vérification.")
                        .size(12.)
                        .color(p.muted),
                );
            });
            return true;
        }
        let Some(view) = &self.unlocked else {
            return false;
        };
        let now = Instant::now();
        if now >= view.until {
            self.unlocked = None;
            return false;
        }
        ui.ctx().request_repaint_after(Duration::from_millis(250));
        let mut close = false;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), 30.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.add_space(-4.);
                close =
                    icon_button(ui, icon::ARROW_LEFT, "Masquer et revenir", p.text2, 17.).clicked();
                ui.label(Text::new("Copie protégée").size(16.).strong().color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, icon::EYE_SLASH, "Masquer maintenant", p.muted, 16.)
                        .clicked()
                    {
                        close = true;
                    }
                });
            },
        );
        if close {
            self.unlocked = None;
            ui.ctx().request_repaint();
            return true;
        }
        ui.add_space(12.);
        notice(ui, p.warn_bg, p.warn_line, |ui| {
            ui.horizontal(|ui| {
                ui.label(Text::new(icon::LOCK_SIMPLE).size(16.).color(p.warn));
                ui.label(Text::new("Masquage dans ").size(12.).color(p.warn_text));
                ui.add_space(-8.);
                ui.label(
                    Text::new(format!("{} s", (view.until - now).as_secs() + 1))
                        .family(FontFamily::Monospace)
                        .size(12.)
                        .color(p.warn_strong),
                );
            });
        });
        ui.add_space(12.);
        let height = ui.available_height() - 14.;
        Frame::new()
            .fill(p.inset)
            .stroke(Stroke::new(1_f32, p.line))
            .corner_radius(10.)
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(height - 24.);
                ScrollArea::vertical()
                    .id_salt(("unlocked", view.id))
                    .show(ui, |ui| {
                        // No editable text field, selection, context menu or clipboard action here.
                        ui.add(
                            Label::new(
                                Text::new(view.text.as_str())
                                    .monospace()
                                    .size(14.)
                                    .color(p.text),
                            )
                            .wrap()
                            .selectable(false),
                        );
                    });
            });
        true
    }

    pub(super) fn privacy_settings(&mut self, ui: &mut Ui, s: &mut Settings) {
        let p = pal(ui);
        card(ui, |ui| {
            if cfg!(target_os = "macos") {
                switch_row(
                    ui,
                    "Protéger les copies confidentielles",
                    Some("Respecte le marquage des gestionnaires de mots de passe."),
                    &mut s.detect_markers,
                );
                divider(ui);
            }
            switch_row(
                ui,
                "Reconnaître les secrets",
                Some("Clés, jetons et mots de passe connus ou probables."),
                &mut s.recognize_secrets,
            );
            divider(ui);
            switch_row(
                ui,
                "Masquer les secrets",
                Some(if s.show_masked {
                    "Affichés sous la forme •••••• dans la liste."
                } else {
                    "Les secrets détectés sont ignorés et retirés de la liste."
                }),
                &mut s.show_masked,
            );
        });
        ui.add_space(14.);
        let text = if !s.show_masked {
            "Les secrets déjà enregistrés restent masqués et disparaissent de la liste, sans être effacés."
        } else if cfg!(target_os = "macos") {
            "Ton mot de passe de session est demandé pour voir un secret pendant 15 s ou pour le copier dans le presse-papiers."
        } else {
            "Les copies protégées ne peuvent être déverrouillées que sur macOS."
        };
        notice(ui, p.warn_bg, p.warn_line, |ui| {
            ui.horizontal_top(|ui| {
                ui.label(Text::new(icon::LOCK_SIMPLE).size(16.).color(p.warn));
                ui.add(Label::new(Text::new(text).size(12.).color(p.warn_text)).wrap());
            });
        });
        if !s.detect_markers || !s.recognize_secrets {
            ui.add_space(14.);
            notice(ui, p.danger_bg, p.danger_line, |ui| {
                ui.horizontal_top(|ui| {
                    ui.label(Text::new(icon::WARNING).size(16.).color(p.danger));
                    ui.add(
                        Label::new(
                            Text::new("Une détection désactivée peut laisser de nouvelles copies apparaître en clair.")
                                .size(12.)
                                .color(p.danger),
                        )
                        .wrap(),
                    );
                });
            });
        }
    }

    #[cfg(target_os = "macos")]
    pub(super) fn excluded_apps(&mut self, ui: &mut Ui, s: &mut Settings) {
        let p = pal(ui);
        section(ui, "Applications exclues");
        let mut add = None;
        card(ui, |ui| {
            Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(6., 10.);
                ui.add(
                    Label::new(
                        Text::new("Les prochaines copies de ces applications seront ignorées. Le signe ≈ indique une source estimée.")
                            .size(12.)
                            .color(p.text3),
                    )
                    .wrap(),
                );
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 88.;
                    let edit = field(ui, &mut self.exclusion, "Nom ou identifiant d’application", w);
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if button(ui, "Ajouter", Btn::Primary, 34.).clicked() || enter {
                        add = Some(std::mem::take(&mut self.exclusion));
                    }
                });
                let open = button(
                    ui,
                    &format!("{}  Choisir parmi les apps ouvertes", icon::MONITOR),
                    Btn::Outline,
                    30.,
                );
                egui::Popup::menu(&open)
                    .width(240.)
                    .show(|ui| {
                        ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                            for (name, bundle) in crate::platform::applications() {
                                if ui.button(&name).on_hover_text(&bundle).clicked() {
                                    add = Some(bundle);
                                    ui.close();
                                }
                            }
                        });
                    });
                if !s.excluded_apps.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6., 6.);
                        s.excluded_apps.retain(|rule| {
                            let galley = ui.painter().layout_no_wrap(
                                rule.clone(),
                                FontId::proportional(12.),
                                p.text,
                            );
                            let (r, _) = ui.allocate_exact_size(
                                vec2(galley.size().x + 36., 28.),
                                Sense::hover(),
                            );
                            ui.painter().rect_filled(r, 7., p.card_line);
                            ui.painter().galley(
                                pos2(r.left() + 10., r.center().y - galley.size().y / 2.),
                                galley,
                                p.text,
                            );
                            let x = Rect::from_center_size(
                                pos2(r.right() - 15., r.center().y),
                                vec2(22., 22.),
                            );
                            let resp = ui
                                .interact(x, ui.id().with(("exclusion", rule)), Sense::click())
                                .on_hover_text("Retirer de la liste")
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if resp.hovered() {
                                ui.painter().rect_filled(x, 5., p.edge);
                            }
                            ui.painter().text(
                                x.center(),
                                Align2::CENTER_CENTER,
                                icon::X,
                                FontId::proportional(11.),
                                if resp.hovered() { p.text } else { p.muted },
                            );
                            !resp.clicked()
                        });
                    });
                }
            });
        });
        if let Some(app) = add {
            let rule = app.trim();
            if !rule.is_empty()
                && !s
                    .excluded_apps
                    .iter()
                    .any(|r| normalize(r) == normalize(rule))
            {
                s.excluded_apps.push(rule.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_secret_returns_to_history() {
        let ctx = Context::default();
        let mut popup = Popup {
            unlocked: Some(Unlocked {
                id: 1,
                text: Zeroizing::new("exemple".into()),
                until: Instant::now(),
            }),
            ..Default::default()
        };
        let _ = ctx.run(RawInput::default(), |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                assert!(!popup.secret_view(ui));
            });
        });
        assert!(!popup.is_revealing());
    }
}
