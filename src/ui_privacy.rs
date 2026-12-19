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
        if self.authenticating {
            ui.add_space(190.);
            ui.vertical_centered(|ui| {
                ui.spinner();
                ui.label("Vérification de l’identité…");
                ui.label("Le contenu reste masqué pendant la vérification.");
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
        ui.horizontal(|ui| {
            close = glyph(ui, icon::ARROW_LEFT, "Masquer et revenir");
            ui.label(Text::new("Copie protégée").size(18.).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if glyph(ui, icon::EYE_SLASH, "Masquer maintenant") {
                    close = true;
                }
            });
        });
        if close {
            self.unlocked = None;
            ui.ctx().request_repaint();
            return true;
        }
        section(
            ui,
            &format!("Masquage dans {} s", (view.until - now).as_secs() + 1),
        );
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("unlocked", view.id))
            .show(ui, |ui| {
                // No editable text field, selection, context menu or clipboard action here.
                ui.add(
                    Label::new(Text::new(view.text.as_str()).monospace().size(15.))
                        .wrap()
                        .selectable(false),
                );
            });
        true
    }

    pub(super) fn privacy_settings(&mut self, ui: &mut Ui, s: &mut Settings) {
        section(ui, "Confidentialité");
        if cfg!(target_os = "macos") {
            ui.checkbox(
                &mut s.detect_markers,
                "Protéger les copies marquées confidentielles",
            ).on_hover_text("Utiliser les marqueurs de confidentialité fournis par certaines applications, dont les gestionnaires de mots de passe.");
        }
        ui.checkbox(
            &mut s.recognize_secrets,
            "Reconnaître les secrets connus ou probables",
        ).on_hover_text("Analyse locale des textes et de l’historique. Des mots de passe peuvent passer inaperçus et des textes ordinaires peuvent être masqués.");
        ui.checkbox(&mut s.show_masked, "Afficher les secrets sous forme de ***")
            .on_hover_text("Décoche pour ignorer les futurs secrets détectés et retirer les anciens de la liste sans les effacer.");
        let text = if !s.show_masked {
            "Les secrets détectés sont ignorés. Ceux déjà enregistrés restent masqués et disparaissent de la liste."
        } else if cfg!(target_os = "macos") {
            "Le mot de passe de session est requis pour voir un secret pendant 15 s ou le copier dans le presse-papiers."
        } else {
            "Les copies protégées ne peuvent être déverrouillées que sur macOS."
        };
        ui.label(Text::new(text).size(12.).color(muted(ui)));
        if !s.detect_markers || !s.recognize_secrets {
            ui.colored_label(
                RED,
                "Une détection désactivée peut laisser de nouvelles copies apparaître en clair.",
            );
        }
        if !cfg!(target_os = "macos") {
            return;
        }
        section(ui, "Applications exclues");
        ui.label(Text::new("Les prochaines copies de ces applications seront ignorées. Le signe ≈ indique une source estimée.").size(12.).color(muted(ui)));
        let mut add = None;
        ui.horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.exclusion)
                    .hint_text("Nom ou identifiant d’application")
                    .desired_width(225.),
            );
            if ui.button("Ajouter").clicked()
                || (edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                add = Some(std::mem::take(&mut self.exclusion));
            }
            ui.menu_button("Ouvertes", |ui| {
                ScrollArea::vertical().max_height(155.).show(ui, |ui| {
                    for (name, bundle) in crate::platform::applications() {
                        if ui.button(&name).on_hover_text(&bundle).clicked() {
                            add = Some(bundle);
                            ui.close();
                        }
                    }
                });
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
        s.excluded_apps.retain(|rule| {
            let mut keep = true;
            ui.horizontal(|ui| {
                keep = !glyph(ui, icon::X, "Retirer de la liste");
                ui.label(rule);
            });
            keep
        });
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
