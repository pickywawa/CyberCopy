//! Right-click menu of the tray icon: the latest texts, screen capture and quit.
use crate::history::Entry;
use std::sync::Arc;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};

const RECENT: usize = 10;
const WIDTH: usize = 48;

pub enum Choice {
    Restore(i64),
    Open,
    Capture,
    Quit,
}

pub struct TrayMenu {
    pub menu: Menu,
    recent: Vec<(MenuId, i64)>,
    open: MenuId,
    capture: MenuId,
    quit: MenuId,
    /// Ids and titles shown, to skip rebuilding when nothing changed.
    shown: Vec<(i64, String)>,
}

/// One line, at most `WIDTH` characters, without control characters.
fn label(title: &str) -> String {
    let line: String = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let mut out: String = line.chars().take(WIDTH).collect();
    if line.chars().count() > WIDTH {
        out.push('…');
    }
    // Menu backends read & as a mnemonic marker: show a look-alike instead.
    out.replace('&', "＆")
}

/// The latest unmasked texts, newest first.
fn recent(rows: &[Arc<Entry>]) -> Vec<(i64, String)> {
    let mut texts: Vec<_> = rows
        .iter()
        .filter(|e| e.thumb.is_none() && e.secret.is_none() && !e.title.trim().is_empty())
        .collect();
    texts.sort_by_key(|e| std::cmp::Reverse(e.date));
    texts
        .into_iter()
        .take(RECENT)
        .map(|e| (e.id, label(&e.title)))
        .collect()
}

impl TrayMenu {
    pub fn new() -> Self {
        let mut this = Self {
            menu: Menu::new(),
            recent: vec![],
            open: MenuId::new(""),
            capture: MenuId::new(""),
            quit: MenuId::new(""),
            shown: vec![],
        };
        this.fill(vec![]);
        this
    }

    fn fill(&mut self, texts: Vec<(i64, String)>) {
        self.menu = Menu::new();
        let _ = self
            .menu
            .append(&MenuItem::new("Presse-papiers", false, None));
        self.recent.clear();
        if texts.is_empty() {
            let _ = self.menu.append(&MenuItem::new("Aucun texte", false, None));
        }
        for (id, title) in &texts {
            let item = MenuItem::new(title, true, None);
            self.recent.push((item.id().clone(), *id));
            let _ = self.menu.append(&item);
        }
        let open = MenuItem::new("Ouvrir l’historique", true, None);
        let capture = MenuItem::new("Capture d’écran", crate::CAPTURE, None);
        let quit = MenuItem::new("Quitter CyberCopy", true, None);
        (self.open, self.capture, self.quit) =
            (open.id().clone(), capture.id().clone(), quit.id().clone());
        let _ = self.menu.append_items(&[
            &PredefinedMenuItem::separator(),
            &open,
            &capture,
            &PredefinedMenuItem::separator(),
            &quit,
        ]);
        self.shown = texts;
    }

    /// Returns true when the menu changed and must be given to the tray icon again.
    pub fn update(&mut self, rows: &[Arc<Entry>]) -> bool {
        let texts = recent(rows);
        if texts == self.shown {
            return false;
        }
        self.fill(texts);
        true
    }

    pub fn choice(&self, event: &MenuEvent) -> Option<Choice> {
        let id = event.id();
        if *id == self.open {
            Some(Choice::Open)
        } else if *id == self.capture {
            Some(Choice::Capture)
        } else if *id == self.quit {
            Some(Choice::Quit)
        } else {
            self.recent
                .iter()
                .find(|(item, _)| item == id)
                .map(|(_, row)| Choice::Restore(*row))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_single_short_lines() {
        assert_eq!(label("a\n  b\tc"), "a b c");
        let long = "x".repeat(80);
        assert_eq!(label(&long).chars().count(), WIDTH + 1);
        assert_eq!(label("R&D"), "R＆D");
    }
}
