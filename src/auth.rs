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
    /// The polkit check; killing it dismisses the agent's dialog.
    #[cfg(target_os = "linux")]
    check: std::sync::Arc<std::sync::Mutex<Option<std::process::Child>>>,
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
fn reason(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::View => "Afficher cette copie protégée pendant 15 secondes.",
        Purpose::Paste => "Utiliser cette copie protégée dans le presse-papiers.",
    }
}

fn reply(proxy: &EventLoopProxy<Event>, serial: u64, id: i64, purpose: Purpose, ok: bool) {
    let grant = ok.then(|| Grant {
        id,
        purpose,
        issued: Instant::now(),
    });
    let _ = proxy.send_event(Event::Authenticated(serial, grant));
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
    _: &winit::window::Window,
) -> Option<Prompt> {
    use objc2::runtime::Bool;
    use objc2_foundation::{NSError, NSString};
    let policy = password_policy()?;
    let reason = NSString::from_str(reason(purpose));
    let callback = block2::RcBlock::new(move |success: Bool, error: *mut NSError| {
        reply(
            &proxy,
            serial,
            id,
            purpose,
            success.as_bool() && error.is_null(),
        );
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

/// Windows Hello (PIN, face, fingerprint) attached to our window. The system owns the
/// credential UI; only the verdict reaches this process.
#[cfg(target_os = "windows")]
pub fn request(
    serial: u64,
    id: i64,
    purpose: Purpose,
    proxy: EventLoopProxy<Event>,
    window: &winit::window::Window,
) -> Option<Prompt> {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
        return None;
    };
    let hwnd = handle.hwnd.get();
    std::thread::spawn(move || {
        let verify = || -> windows::core::Result<bool> {
            use windows::{
                Security::Credentials::UI::{
                    UserConsentVerificationResult, UserConsentVerifier,
                    UserConsentVerifierAvailability,
                },
                Win32::{
                    Foundation::HWND,
                    System::WinRT::{
                        IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize,
                    },
                },
                core::HSTRING,
            };
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            if UserConsentVerifier::CheckAvailabilityAsync()?.get()?
                != UserConsentVerifierAvailability::Available
            {
                return Ok(false);
            }
            let interop =
                windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
            let op: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe {
                interop.RequestVerificationForWindowAsync(
                    HWND(hwnd as *mut _),
                    &HSTRING::from(reason(purpose)),
                )?
            };
            Ok(op.get()? == UserConsentVerificationResult::Verified)
        };
        reply(&proxy, serial, id, purpose, verify().unwrap_or(false));
    });
    Some(Prompt { serial })
}

/// polkit asks the session password through the desktop's agent. The action
/// app.cybercopy.reveal (auth_self) ships with the .deb package.
#[cfg(target_os = "linux")]
pub const POLKIT_ACTION: &str = "app.cybercopy.reveal";

#[cfg(target_os = "linux")]
pub fn request(
    serial: u64,
    id: i64,
    purpose: Purpose,
    proxy: EventLoopProxy<Event>,
    _: &winit::window::Window,
) -> Option<Prompt> {
    use std::process::{Command, Stdio};
    let installed = ["/usr/share/polkit-1/actions", "/etc/polkit-1/actions"]
        .iter()
        .any(|d| {
            std::path::Path::new(d)
                .join(format!("{POLKIT_ACTION}.policy"))
                .exists()
        });
    if !installed {
        return None;
    }
    let child = Command::new("pkcheck")
        .args([
            "--action-id",
            POLKIT_ACTION,
            "--allow-user-interaction",
            "--process",
        ])
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let check = std::sync::Arc::new(std::sync::Mutex::new(Some(child)));
    let waiting = check.clone();
    std::thread::spawn(move || {
        // Poll so that Drop can kill the check while we wait.
        let ok = loop {
            let mut slot = waiting.lock().unwrap();
            let Some(child) = slot.as_mut() else {
                break false;
            };
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Ok(None) => {}
                Err(_) => break false,
            }
            drop(slot);
            std::thread::sleep(Duration::from_millis(100));
        };
        reply(&proxy, serial, id, purpose, ok);
    });
    Some(Prompt { serial, check })
}

#[cfg(target_os = "linux")]
impl Drop for Prompt {
    fn drop(&mut self) {
        if let Some(mut child) = self.check.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn request(
    _: u64,
    _: i64,
    _: Purpose,
    _: EventLoopProxy<Event>,
    _: &winit::window::Window,
) -> Option<Prompt> {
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
