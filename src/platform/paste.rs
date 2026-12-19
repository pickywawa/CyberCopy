//! macOS paste handoff. Only a successful, user-initiated restore can start one.
use super::Receipt;
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSRunningApplication, NSWorkspace};
use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGPreflightPostEventAccess, CGRequestPostEventAccess,
};
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_millis(140);
const TIMEOUT: Duration = Duration::from_millis(1100);

#[derive(Default)]
pub struct Paste {
    target: Option<Retained<NSRunningApplication>>,
    pending: Option<(Receipt, Instant)>,
    prompted: bool,
}

#[derive(PartialEq, Debug)]
enum Step {
    Wait,
    Cancel,
    Send,
}

fn decide(elapsed: Duration, same_clip: bool, target_active: bool, other_active: bool) -> Step {
    if !same_clip || other_active || elapsed >= TIMEOUT {
        Step::Cancel
    } else if target_active && elapsed >= SETTLE {
        Step::Send
    } else {
        Step::Wait
    }
}

impl Paste {
    pub fn remember(&mut self, demo: bool) {
        self.pending = None;
        self.target = if demo {
            None
        } else {
            NSWorkspace::sharedWorkspace()
                .frontmostApplication()
                .filter(|app| {
                    app.processIdentifier() > 0
                        && app.processIdentifier() != std::process::id() as i32
                })
        };
    }

    pub fn return_focus(&self) {
        if let Some(target) = &self.target
            && !target.isTerminated()
            && CGPreflightPostEventAccess()
        {
            let app = objc2_app_kit::NSApplication::sharedApplication(
                objc2::MainThreadMarker::new().unwrap(),
            );
            if !app.isActive() {
                return;
            }
            if objc2::available!(macos = 14.0) {
                app.yieldActivationToApplication(target);
            }
            target.activateWithOptions(objc2_app_kit::NSApplicationActivationOptions::empty());
        }
    }

    pub fn needs_permission(&self) -> bool {
        self.prompted && !CGPreflightPostEventAccess()
    }

    // Called after the popup has hidden. Never replay a paste after a permission dialog.
    pub fn begin(&mut self, receipt: Receipt) -> Result<(), &'static str> {
        if self.target.is_none() {
            return Err("Copie prête. Aucune application précédente à cibler. Utilise Cmd + V.");
        }
        if !CGPreflightPostEventAccess() {
            if !self.prompted {
                self.prompted = true;
                CGRequestPostEventAccess();
            }
            return Ok(());
        }
        self.pending = Some((receipt, Instant::now()));
        Ok(())
    }

    // Run on the AppKit event loop, without blocking the change of focus.
    pub fn tick(&mut self) -> Result<Option<Instant>, &'static str> {
        let (Some((receipt, start)), Some(target)) = (&self.pending, &self.target) else {
            return Ok(None);
        };
        let now = Instant::now();
        let elapsed = now.duration_since(*start);
        if elapsed < SETTLE {
            return Ok(Some(*start + SETTLE));
        }
        let front = NSWorkspace::sharedWorkspace().frontmostApplication();
        let active = front.as_ref() == Some(target) && target.isActive();
        let other = front.as_ref().is_some_and(|app| {
            app != target && app.processIdentifier() != std::process::id() as i32
        });
        let same_clip = NSPasteboard::generalPasteboard().changeCount() == receipt.0;
        let decision = decide(elapsed, same_clip, active, other || target.isTerminated());
        if decision == Step::Wait {
            return Ok(Some(now + Duration::from_millis(15)));
        }
        self.pending = None;
        if decision == Step::Cancel || !CGPreflightPostEventAccess() {
            return Err("Collage annulé. La cible ou le presse-papiers a changé.");
        }
        // Address only the original process, never the global keyboard stream.
        if !paste_keys(|event| CGEvent::post_to_pid(target.processIdentifier(), Some(event))) {
            return Err("Copie prête. Utilise Cmd + V pour coller.");
        }
        Ok(None)
    }
}

fn paste_keys(mut send: impl FnMut(&CGEvent)) -> bool {
    const ANSI_V: u16 = 0x09;
    let (Some(down), Some(up)) = (
        CGEvent::new_keyboard_event(None, ANSI_V, true),
        CGEvent::new_keyboard_event(None, ANSI_V, false),
    ) else {
        return false;
    };
    for event in [down, up] {
        CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
        send(&event);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_graphics::{CGEventField, CGEventType};

    #[test]
    fn only_send_after_focus_returns_with_original_clip() {
        assert_eq!(decide(Duration::ZERO, true, true, false), Step::Wait);
        assert_eq!(decide(SETTLE, true, false, false), Step::Wait);
        assert_eq!(decide(SETTLE, true, true, false), Step::Send);
        assert_eq!(decide(SETTLE, true, false, true), Step::Cancel);
        assert_eq!(decide(SETTLE, false, true, false), Step::Cancel);
        assert_eq!(decide(TIMEOUT, true, true, false), Step::Cancel);
    }

    #[test]
    fn emits_only_command_v_without_contacting_another_app() {
        let mut types = vec![];
        assert!(paste_keys(|e| {
            assert_eq!(
                CGEvent::integer_value_field(Some(e), CGEventField::KeyboardEventKeycode),
                9
            );
            assert_eq!(CGEvent::flags(Some(e)), CGEventFlags::MaskCommand);
            types.push(CGEvent::r#type(Some(e)));
        }));
        assert_eq!(types, [CGEventType::KeyDown, CGEventType::KeyUp]);
    }
}
