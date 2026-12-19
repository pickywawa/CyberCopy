//! One authentication per item and operation. Only the macOS callback issues a grant.
use crate::Event;
use std::time::{Duration, Instant};
use winit::event_loop::EventLoopProxy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    View,
    Paste,
}

pub struct Grant {
    id: i64,
    purpose: Purpose,
    issued: Instant,
}

impl Grant {
    pub fn id(&self) -> i64 {
        self.id
    }
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
    pub fn valid(&self) -> bool {
        self.issued.elapsed() < Duration::from_secs(5)
    }
}

#[cfg(target_os = "macos")]
use objc2_local_authentication::{LAAccessControlOperation, LAContext};

pub struct Prompt {
    pub serial: u64,
    #[cfg(target_os = "macos")]
    context: objc2::rc::Retained<LAContext>,
}

#[cfg(target_os = "macos")]
fn password_policy() -> Option<objc2_core_foundation::CFRetained<objc2_security::SecAccessControl>>
{
    use objc2_security::{
        SecAccessControl, SecAccessControlCreateFlags, kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
    };
    // Apple owns this immutable CFString. Passing a null error pointer is supported.
    unsafe {
        SecAccessControl::with_flags(
            None,
            kSecAttrAccessibleWhenUnlockedThisDeviceOnly,
            SecAccessControlCreateFlags::DevicePasscode,
            std::ptr::null_mut(),
        )
    }
}

#[cfg(target_os = "macos")]
impl Drop for Prompt {
    fn drop(&mut self) {
        // The context belongs only to this request. Cancel a pending system sheet on dismissal.
        unsafe { self.context.invalidate() }
    }
}

#[cfg(target_os = "macos")]
pub fn request(
    serial: u64,
    id: i64,
    purpose: Purpose,
    proxy: EventLoopProxy<Event>,
) -> Option<Prompt> {
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    let policy = password_policy()?;
    let reason = NSString::from_str(match purpose {
        Purpose::View => "Afficher cette copie protégée pendant 15 secondes.",
        Purpose::Paste => "Utiliser cette copie protégée dans le presse-papiers.",
    });
    let callback = block2::RcBlock::new(move |success: Bool, error: *mut NSError| {
        let grant = (success.as_bool() && error.is_null()).then(|| Grant {
            id,
            purpose,
            issued: Instant::now(),
        });
        let _ = proxy.send_event(Event::Authenticated(serial, grant));
    });
    // The system owns the password field. No credentials enter our process.
    // The copied reply block sends an event only, without calling AppKit from a background thread.
    unsafe {
        let context = LAContext::new();
        context.evaluateAccessControl_operation_localizedReason_reply(
            &policy,
            LAAccessControlOperation::UseItem,
            &reason,
            &callback,
        );
        Some(Prompt { serial, context })
    }
}

#[cfg(not(target_os = "macos"))]
pub fn request(_: u64, _: i64, _: Purpose, _: EventLoopProxy<Event>) -> Option<Prompt> {
    None
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn creates_native_session_password_policy() {
    assert!(password_policy().is_some());
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn no_access_without_user_interaction() {
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    let (tx, rx) = std::sync::mpsc::channel();
    let reply = block2::RcBlock::new(move |ok: Bool, err: *mut NSError| {
        let code = unsafe { err.as_ref() }.map(|e| e.code());
        let _ = tx.send((ok.as_bool(), code));
    });
    let policy = password_policy().unwrap();
    // Disallow UI so this test never asks for user credentials.
    unsafe {
        let ctx = LAContext::new();
        ctx.setInteractionNotAllowed(true);
        ctx.evaluateAccessControl_operation_localizedReason_reply(
            &policy,
            LAAccessControlOperation::UseItem,
            &NSString::from_str("Test sans interaction"),
            &reply,
        );
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            (false, Some(-1004))
        );
    }
}

#[cfg(test)]
#[test]
fn only_fresh_authorization_for_the_same_secret_works() -> anyhow::Result<()> {
    use crate::history::{Clip, History, Settings};
    let mut db = History::memory()?;
    let s = Settings::default();
    db.add(Clip::Text("note".into()), &s)?;
    db.add(Clip::Text("storepass=exemple".into()), &s)?;
    let rows = db.list()?;
    let mut grant = Grant {
        id: rows[0].id,
        purpose: Purpose::View,
        issued: Instant::now(),
    };
    assert_eq!(db.unlock(&grant)?.as_str(), "storepass=exemple");
    grant.issued -= Duration::from_secs(6);
    assert!(db.unlock(&grant).is_err());
    grant.issued = Instant::now();
    grant.id = rows[1].id;
    assert!(db.unlock(&grant).is_err());
    grant.id = rows[0].id;
    db.remove(Some(grant.id))?;
    assert!(db.unlock(&grant).is_err());
    Ok(())
}
