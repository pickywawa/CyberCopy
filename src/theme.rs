//! Interface themes: the built-in set, palettes derived from three colors,
//! and the small JSON format used to import and export them.

use anyhow::{Result, ensure};
use egui::{Color32 as C, Context, CornerRadius, Id, Stroke, Visuals};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A theme as stored in the settings and in exported `.json` files.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub dark: bool,
    #[serde(with = "hex")]
    pub background: C,
    #[serde(with = "hex")]
    pub surface: C,
    #[serde(with = "hex")]
    pub accent: C,
}

/// Every color the interface paints with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub panel: C,
    pub border: C,
    pub inset: C,
    pub line: C,
    pub footer: C,
    pub raised: C,
    pub edge: C,
    pub card: C,
    pub card_line: C,
    pub track: C,
    pub text: C,
    pub text2: C,
    pub text3: C,
    pub muted: C,
    pub accent: C,
    pub accent_text: C,
    pub accent_hover: C,
    pub notice: C,
    pub notice_line: C,
    pub glyph_bg: C,
    pub selected: C,
    pub selected_line: C,
    pub halo: C,
    pub success: C,
    pub success_bg: C,
    pub warn: C,
    pub warn_bg: C,
    pub warn_line: C,
    pub warn_text: C,
    pub warn_strong: C,
    pub danger: C,
    pub danger_bg: C,
    pub danger_line: C,
    pub danger_button: C,
    pub danger_hover: C,
    pub danger_detail: C,
    pub logo_stroke: C,
    pub logo_fill: C,
    pub dots: C,
    pub shadow: C,
}

const fn rgb(hex: u32) -> C {
    C::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

fn mix(a: C, b: C, t: f32) -> C {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    C::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn alpha(c: C, a: f32) -> C {
    C::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a * 255.).round() as u8)
}

const NUIT_ACCENT: C = rgb(0x5b3ee6);

/// The dark palette of the design, color for color.
const NUIT: Palette = Palette {
    dark: true,
    panel: rgb(0x141925),
    border: rgb(0x262d3d),
    inset: rgb(0x0f131d),
    line: rgb(0x222838),
    footer: rgb(0x10141e),
    raised: rgb(0x1c2230),
    edge: rgb(0x2a3142),
    card: rgb(0x181d2a),
    card_line: rgb(0x232a3a),
    track: rgb(0x2e3548),
    text: rgb(0xe8eaf2),
    text2: rgb(0xc4c9d6),
    text3: rgb(0xa3aabb),
    muted: rgb(0x8b93a7),
    accent: NUIT_ACCENT,
    accent_text: rgb(0xa796ff),
    accent_hover: rgb(0xc7bbff),
    notice: rgb(0x1b1830),
    notice_line: rgb(0x2f2856),
    glyph_bg: rgb(0x231d42),
    selected: C::from_rgba_premultiplied(15, 10, 37, 41),
    selected_line: C::from_rgba_premultiplied(56, 45, 115, 115),
    halo: C::from_rgba_premultiplied(20, 14, 51, 56),
    success: rgb(0x4ade80),
    success_bg: rgb(0x12261f),
    warn: rgb(0xf5a524),
    warn_bg: rgb(0x2a1f14),
    warn_line: rgb(0x4a3418),
    warn_text: rgb(0xe9d2b0),
    warn_strong: rgb(0xf5c36b),
    danger: rgb(0xff8fa3),
    danger_bg: rgb(0x1e1419),
    danger_line: rgb(0x4a2230),
    danger_button: rgb(0x7a2a3c),
    danger_hover: rgb(0x3a1820),
    danger_detail: rgb(0xc99aa6),
    logo_stroke: rgb(0xefe6cf),
    logo_fill: rgb(0x4a4334),
    dots: rgb(0x1f2533),
    shadow: C::from_rgba_premultiplied(0, 0, 0, 140),
};

/// The light palette of the design.
const CLAIR: Palette = Palette {
    dark: false,
    panel: rgb(0xffffff),
    border: rgb(0xdfe2ec),
    inset: rgb(0xf4f5f9),
    line: rgb(0xe3e6ee),
    footer: rgb(0xf8f9fc),
    raised: rgb(0xf1f2f7),
    edge: rgb(0xd7dbe6),
    card: rgb(0xf8f9fc),
    card_line: rgb(0xe6e8f0),
    track: rgb(0xc9cedb),
    text: rgb(0x161a26),
    text2: rgb(0x3c4252),
    text3: rgb(0x555c6e),
    muted: rgb(0x646b7d),
    accent: NUIT_ACCENT,
    accent_text: NUIT_ACCENT,
    accent_hover: rgb(0x4a2fd0),
    notice: rgb(0xf1edff),
    notice_line: rgb(0xddd4ff),
    glyph_bg: rgb(0xece8ff),
    selected: C::from_rgba_premultiplied(9, 6, 23, 26),
    selected_line: C::from_rgba_premultiplied(56, 45, 115, 115),
    halo: C::from_rgba_premultiplied(20, 14, 51, 56),
    success: rgb(0x15803d),
    success_bg: rgb(0xe3f7ea),
    warn: rgb(0xb45309),
    warn_bg: rgb(0xfff4e0),
    warn_line: rgb(0xf6dcae),
    warn_text: rgb(0x6b3f0b),
    warn_strong: rgb(0x92400e),
    danger: rgb(0xbe123c),
    danger_bg: rgb(0xfff1f3),
    danger_line: rgb(0xf3c4cd),
    danger_button: rgb(0xe8a0ae),
    danger_hover: rgb(0xffe4e8),
    danger_detail: rgb(0x9f1239),
    logo_stroke: rgb(0x4a4334),
    logo_fill: rgb(0xefe6cf),
    dots: rgb(0xd9dce6),
    shadow: C::from_rgba_premultiplied(3, 4, 6, 41),
};

fn builtin(name: &str, dark: bool, background: u32, surface: u32, accent: u32) -> Theme {
    Theme {
        name: name.into(),
        dark,
        background: rgb(background),
        surface: rgb(surface),
        accent: rgb(accent),
    }
}

/// The themes shipped with CyberCopy, in menu order.
pub fn builtins() -> Vec<Theme> {
    vec![
        builtin("Nuit", true, 0x141925, 0x232a3a, 0x5b3ee6),
        builtin("Graphite", true, 0x17181b, 0x2a2b30, 0x52525b),
        builtin("Océan", true, 0x0f1b24, 0x1d3346, 0x0e7490),
        builtin("Forêt", true, 0x121a16, 0x22342a, 0x15803d),
        builtin("Braise", true, 0x1c1412, 0x33231e, 0xc2410c),
        builtin("Clair", false, 0xf4f4f8, 0xdfe1ea, 0x5b3ee6),
        builtin("Papier", false, 0xf6f1e7, 0xe4dccb, 0x9a3412),
        builtin("Contraste", true, 0x000000, 0x3a3a3a, 0x7c63ff),
    ]
}

/// Built-in themes followed by the user's own, without duplicate names.
pub fn all(custom: &[Theme]) -> Vec<Theme> {
    let mut list = builtins();
    for t in custom {
        if !list.iter().any(|b| b.name == t.name) {
            list.push(t.clone());
        }
    }
    list
}

pub fn is_builtin(name: &str) -> bool {
    builtins().iter().any(|t| t.name == name)
}

impl Theme {
    pub fn palette(&self) -> Palette {
        match self.name.as_str() {
            "Nuit" if self == &builtins()[0] => return NUIT,
            "Clair" if self == &builtins()[5] => return CLAIR,
            _ => {}
        }
        let (b, s, a) = (self.background, self.surface, self.accent);
        let base = if self.dark { NUIT } else { CLAIR };
        let accent_text = if self.dark {
            mix(a, C::WHITE, 0.45)
        } else {
            mix(a, C::BLACK, 0.08)
        };
        let mut p = Palette {
            accent: a,
            accent_text,
            accent_hover: if self.dark {
                mix(a, C::WHITE, 0.62)
            } else {
                mix(a, C::BLACK, 0.2)
            },
            selected: alpha(a, if self.dark { 0.16 } else { 0.10 }),
            selected_line: alpha(accent_text, 0.45),
            halo: alpha(a, 0.22),
            ..base
        };
        if self.dark {
            let text = if b == C::BLACK { C::WHITE } else { base.text };
            p.panel = b;
            p.inset = mix(b, C::BLACK, 0.25);
            p.footer = mix(b, C::BLACK, 0.18);
            p.raised = mix(b, s, 0.55);
            p.card = mix(b, s, 0.3);
            p.card_line = s;
            p.line = mix(b, s, 0.9);
            p.border = mix(s, text, 0.02);
            p.edge = mix(s, text, 0.04);
            p.track = mix(s, text, 0.07);
            p.text = text;
            p.notice = mix(b, a, 0.12);
            p.notice_line = mix(b, a, 0.32);
            p.glyph_bg = mix(b, a, 0.22);
            p.dots = mix(b, s, 0.7);
        } else {
            p.panel = mix(b, C::WHITE, 0.65);
            p.inset = b;
            p.footer = mix(b, C::WHITE, 0.5);
            p.raised = mix(b, s, 0.25);
            p.card = mix(b, C::WHITE, 0.5);
            p.card_line = mix(s, C::WHITE, 0.35);
            p.line = mix(s, C::WHITE, 0.4);
            p.border = mix(s, C::WHITE, 0.25);
            p.edge = s;
            p.track = mix(s, C::BLACK, 0.1);
            p.notice = mix(C::WHITE, a, 0.08);
            p.notice_line = mix(C::WHITE, a, 0.22);
            p.glyph_bg = mix(C::WHITE, a, 0.12);
            p.dots = mix(s, C::WHITE, 0.15);
        }
        p
    }

    /// Reads an exported theme and checks that it can be shown.
    pub fn import(bytes: &[u8]) -> Result<Self> {
        let mut theme: Theme = serde_json::from_slice(bytes)?;
        theme.name = theme.name.trim().chars().take(32).collect();
        ensure!(!theme.name.is_empty(), "Le thème n’a pas de nom.");
        Ok(theme)
    }

    pub fn export(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }
}

/// The theme to show: the chosen one, or Nuit / Clair following the system.
pub fn resolve(
    ctx: &Context,
    chosen: Option<&str>,
    legacy_dark: Option<bool>,
    custom: &[Theme],
) -> Theme {
    let list = all(custom);
    let dark = match chosen {
        Some(name) => {
            if let Some(t) = list.iter().find(|t| t.name == name) {
                return t.clone();
            }
            true
        }
        None => legacy_dark.unwrap_or_else(|| {
            ctx.system_theme().unwrap_or(egui::Theme::Dark) == egui::Theme::Dark
        }),
    };
    list[if dark { 0 } else { 5 }].clone()
}

/// Makes `palette` current: egui's own widgets follow it and the interface
/// reads it back with [`get`].
pub fn apply(ctx: &Context, p: Palette) {
    if ctx.data(|d| d.get_temp::<Palette>(Id::new("cybercopy-palette"))) == Some(p) {
        return;
    }
    ctx.set_theme(if p.dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    });
    ctx.data_mut(|d| d.insert_temp(Id::new("cybercopy-palette"), p));
    ctx.style_mut(|style| {
        let v = &mut style.visuals;
        *v = if p.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        v.panel_fill = p.panel;
        v.window_fill = p.panel;
        v.window_stroke = Stroke::new(1_f32, p.edge);
        v.window_corner_radius = CornerRadius::same(10);
        v.menu_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = p.inset;
        v.faint_bg_color = p.card;
        v.code_bg_color = p.raised;
        v.hyperlink_color = p.accent_text;
        v.override_text_color = Some(p.text);
        v.selection.stroke = Stroke::new(1_f32, p.accent_text);
        v.text_edit_bg_color = Some(p.inset);
        v.slider_trailing_fill = true;
        for (w, fill) in [
            (&mut v.widgets.noninteractive, p.panel),
            (&mut v.widgets.inactive, p.raised),
            (&mut v.widgets.hovered, p.card_line),
            (&mut v.widgets.active, p.edge),
            (&mut v.widgets.open, p.raised),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.corner_radius = CornerRadius::same(7);
            w.fg_stroke.color = p.text2;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1_f32, p.card_line);
        v.widgets.inactive.bg_stroke = Stroke::new(1_f32, p.edge);
        v.widgets.hovered.bg_stroke = Stroke::new(1_f32, p.edge);
        v.widgets.active.bg_stroke = Stroke::new(1_f32, p.accent_text);
        v.widgets.inactive.fg_stroke.color = p.text2;
        v.widgets.hovered.fg_stroke.color = p.text;
        v.widgets.active.fg_stroke.color = p.text;
        v.selection.bg_fill = alpha(p.accent, 0.38);
    });
}

/// Interface fonts: egui's defaults with Phosphor icons as a fallback for
/// both families, plus the filled icon variant under its own family.
pub fn fonts() -> egui::FontDefinitions {
    use egui::FontFamily;
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "phosphor".into(),
        egui_phosphor::Variant::Regular.font_data().into(),
    );
    fonts.font_data.insert(
        "phosphor-fill".into(),
        egui_phosphor::Variant::Fill.font_data().into(),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(keys) = fonts.families.get_mut(&family) {
            keys.insert(1, "phosphor".into());
        }
    }
    fonts.families.insert(
        FontFamily::Name("phosphor-fill".into()),
        vec!["phosphor-fill".into()],
    );
    fonts
}

pub fn fill_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("phosphor-fill".into()))
}

/// The palette made current by [`apply`] (Nuit before the first frame).
pub fn get(ctx: &Context) -> Palette {
    ctx.data(|d| d.get_temp(Id::new("cybercopy-palette")))
        .unwrap_or(NUIT)
}

mod hex {
    use super::*;

    pub fn serialize<S: Serializer>(c: &C, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b()))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<C, D::Error> {
        let text = String::deserialize(d)?;
        parse(&text).ok_or_else(|| serde::de::Error::custom(format!("couleur invalide : {text}")))
    }

    pub fn parse(text: &str) -> Option<C> {
        let digits = text.trim().strip_prefix('#')?;
        if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(digits, 16).ok().map(rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_keep_the_design_palettes() {
        assert_eq!(builtins()[0].palette(), NUIT);
        assert_eq!(builtins()[5].palette(), CLAIR);
        assert_eq!(builtins().len(), 8);
    }

    #[test]
    fn export_import_roundtrip_and_validation() -> Result<()> {
        let forest = builtins()[3].clone();
        let text = String::from_utf8(forest.export())?;
        assert!(text.contains("\"accent\": \"#15803d\""));
        assert_eq!(Theme::import(text.as_bytes())?, forest);
        assert!(Theme::import(br##"{"name":"X","dark":true,"background":"#12","surface":"#000000","accent":"#000000"}"##).is_err());
        assert!(Theme::import(br##"{"name":"  ","dark":true,"background":"#000000","surface":"#000000","accent":"#000000"}"##).is_err());
        Ok(())
    }

    #[test]
    fn derived_palette_stays_close_to_the_design() {
        let mut nuit = builtins()[0].clone();
        nuit.name = "Copie".into();
        let p = nuit.palette();
        let near = |a: C, b: C| {
            (a.r() as i32 - b.r() as i32).abs() < 16
                && (a.g() as i32 - b.g() as i32).abs() < 16
                && (a.b() as i32 - b.b() as i32).abs() < 16
        };
        for (got, want) in [
            (p.inset, NUIT.inset),
            (p.footer, NUIT.footer),
            (p.raised, NUIT.raised),
            (p.card, NUIT.card),
            (p.accent_text, NUIT.accent_text),
        ] {
            assert!(near(got, want), "{got:?} != {want:?}");
        }
    }
}
