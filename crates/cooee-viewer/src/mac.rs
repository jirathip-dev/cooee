#![allow(
    unsafe_code,
    reason = "UserNotifications, LocalAuthentication and CoreGraphics are called by name"
)]

use std::time::Duration;

use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString};

/// Whether macOS shows this app's notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Unasked,
    Allowed,
    Blocked,
    Unavailable,
}

/// How proving that the owner is there ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
    Owner,
    Cancelled,
    Failed(String),
}

const NOT_DETERMINED: isize = 0;
const DENIED: isize = 1;
const NO_BANNER: isize = 0;
const ALERT_AND_SOUND: usize = 0b110;
const OWNER_AUTHENTICATION: isize = 2;
const CANCELS: [isize; 3] = [-2, -4, -9];
const THIS_LOGIN: i32 = 0;
const ANY_INPUT: u32 = u32::MAX;
const NO_NAP: u64 = 0x00EF_FFFF;

#[link(name = "UserNotifications", kind = "framework")]
unsafe extern "C" {}

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
    fn CGSessionCopyCurrentDictionary() -> *mut AnyObject;
}

fn center() -> Option<Retained<AnyObject>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    // SAFETY: the class method takes nothing and returns the shared center; outside a bundle it would abort.
    unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] }
}

/// This app's id in macOS, which its page in System Settings goes by; none outside a bundle.
#[must_use]
pub fn bundle_id() -> Option<String> {
    NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
}

const fn read(status: isize, style: isize) -> Permission {
    match (status, style) {
        (NOT_DETERMINED, _) => Permission::Unasked,
        (DENIED, _) | (_, NO_BANNER) => Permission::Blocked,
        _ => Permission::Allowed,
    }
}

/// Tells `then`, on some thread, whether macOS shows this app's notifications; never while macOS can't say.
pub fn permission(then: impl Fn(Permission) + Send + 'static) {
    let Some(center) = center() else {
        return then(Permission::Unavailable);
    };
    let settled = RcBlock::new(move |settings: *mut AnyObject| {
        if settings.is_null() {
            return;
        }
        // SAFETY: the settings aren't null and live through the call; both properties are `NSInteger`s.
        let (status, style): (isize, isize) = unsafe {
            (
                msg_send![settings, authorizationStatus],
                msg_send![settings, alertStyle],
            )
        };
        then(read(status, style));
    });
    // SAFETY: the center copies the block, which takes the one settings object.
    unsafe {
        let () = msg_send![&center, getNotificationSettingsWithCompletionHandler: &*settled];
    }
}

/// Asks the owner to allow notifications: macOS asks once, and later answers at once.
pub fn ask_permission(then: impl Fn() + Send + 'static) {
    let Some(center) = center() else {
        return then();
    };
    let answered = RcBlock::new(move |_: Bool, _: *mut NSError| then());
    // SAFETY: the center copies the block, which takes a `BOOL` and an error.
    unsafe {
        let () = msg_send![&center, requestAuthorizationWithOptions: ALERT_AND_SOUND, completionHandler: &*answered];
    }
}

fn proof(ok: bool, error: Option<(isize, String)>) -> Proof {
    match error {
        _ if ok => Proof::Owner,
        Some((code, _)) if CANCELS.contains(&code) => Proof::Cancelled,
        Some((_, why)) => Proof::Failed(why),
        None => Proof::Failed("macOS didn’t say why.".to_owned()),
    }
}

/// An open question for Touch ID: dropping it takes the question off the screen, which counts as a cancel.
#[must_use]
pub struct Prompt(Retained<AnyObject>);

impl Drop for Prompt {
    fn drop(&mut self) {
        // SAFETY: the context is retained, and ending one that has answered changes nothing.
        unsafe {
            let () = msg_send![&*self.0, invalidate];
        }
    }
}

/// Asks for Touch ID, or the Mac's password where there is none, to `reason` ("allow Chief to …"); tells `then` on some thread.
pub fn prove_owner(reason: &str, then: impl Fn(Proof) + Send + 'static) -> Prompt {
    let context = context();
    evaluate(&context, reason, then);
    Prompt(context)
}

fn context() -> Retained<AnyObject> {
    // SAFETY: a new context, made and initialised as any object.
    unsafe {
        let made: Allocated<AnyObject> = msg_send![class!(LAContext), alloc];
        msg_send![made, init]
    }
}

fn evaluate(context: &Retained<AnyObject>, reason: &str, then: impl Fn(Proof) + Send + 'static) {
    let kept = context.clone();
    let answered = RcBlock::new(move |ok: Bool, error: *mut NSError| {
        let _open = &kept;
        // SAFETY: the error is null or lives through the call.
        let error = unsafe { error.as_ref() };
        let error = error.map(|e| (e.code(), e.localizedDescription().to_string()));
        then(proof(ok.as_bool(), error));
    });
    let reason = NSString::from_str(reason);
    // SAFETY: the reason isn't empty, and the context copies the block, which keeps the context until it answers.
    unsafe {
        let () = msg_send![&**context, evaluatePolicy: OWNER_AUTHENTICATION, localizedReason: &*reason, reply: &*answered];
    }
}

/// While it is held macOS doesn't slow this app down behind other windows. The Mac may still sleep.
pub struct Awake(Retained<AnyObject>);

impl Awake {
    #[must_use]
    pub fn start(reason: &str) -> Self {
        let reason = NSString::from_str(reason);
        // SAFETY: the options are a plain number, and the token it returns is retained.
        Self(unsafe {
            let process: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
            msg_send![&process, beginActivityWithOptions: NO_NAP, reason: &*reason]
        })
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: the token is this activity's own, ended once.
        unsafe {
            let process: Retained<AnyObject> = msg_send![class!(NSProcessInfo), processInfo];
            let () = msg_send![&process, endActivity: &*self.0];
        }
    }
}

/// How long ago the owner last used the keyboard, mouse or trackpad.
#[must_use]
pub fn idle() -> Duration {
    // SAFETY: a plain read of two numbers it knows.
    let seconds = unsafe { CGEventSourceSecondsSinceLastEventType(THIS_LOGIN, ANY_INPUT) };
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}

/// Whether the screen is locked, or another person is at the Mac.
#[must_use]
pub fn locked() -> bool {
    // SAFETY: it returns null or a dictionary this owns, and a CFDictionary is an NSDictionary.
    let session = unsafe { Retained::from_raw(CGSessionCopyCurrentDictionary()) };
    let Some(session) = session else {
        return true;
    };
    let said = |key: &str| {
        // SAFETY: the dictionary's keys are strings and these values are numbers, or missing.
        unsafe {
            let value: Option<Retained<AnyObject>> =
                msg_send![&session, objectForKey: &*NSString::from_str(key)];
            value.map(|v| -> bool { msg_send![&v, boolValue] })
        }
    };
    said("CGSSessionScreenIsLocked") == Some(true) || said("kCGSSessionOnConsoleKey") == Some(false)
}

#[cfg(test)]
mod tests {
    use block2::Block;
    use objc2::sel;

    use super::*;

    #[test]
    fn a_permission_without_banners_counts_as_blocked() {
        let (provisional, banner) = (3, 1);
        assert_eq!(read(NOT_DETERMINED, NO_BANNER), Permission::Unasked);
        assert_eq!(read(DENIED, banner), Permission::Blocked);
        assert_eq!(read(2, NO_BANNER), Permission::Blocked);
        assert_eq!(read(2, banner), Permission::Allowed);
        assert_eq!(read(provisional, banner), Permission::Allowed);
    }

    #[test]
    fn a_program_outside_a_bundle_has_no_notifications() {
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            permission(move |p| tx.send(p).unwrap());
            assert_eq!(rx.recv().unwrap(), Permission::Unavailable);
        }
    }

    type Answered = *mut Block<dyn Fn(Bool, *mut NSError)>;

    #[test]
    fn macos_takes_and_returns_what_is_sent_here() {
        let settings = class!(UNNotificationSettings);
        let center = class!(UNUserNotificationCenter);
        let said = [
            settings.verify_sel::<(), isize>(sel!(authorizationStatus)),
            settings.verify_sel::<(), isize>(sel!(alertStyle)),
            center.verify_sel::<(*mut Block<dyn Fn(*mut AnyObject)>,), ()>(sel!(
                getNotificationSettingsWithCompletionHandler:
            )),
            center.verify_sel::<(usize, Answered), ()>(sel!(
                requestAuthorizationWithOptions:completionHandler:
            )),
            class!(LAContext).verify_sel::<(isize, *mut NSString, Answered), ()>(sel!(
                evaluatePolicy:localizedReason:reply:
            )),
            class!(LAContext).verify_sel::<(), ()>(sel!(invalidate)),
        ];
        let wrong = said.into_iter().filter_map(Result::err);
        assert_eq!(wrong.map(|e| e.to_string()).collect::<Vec<_>>(), [""; 0]);
    }

    #[test]
    fn only_the_owner_passes_and_a_cancel_is_no_failure() {
        let error = |code| Some((code, "No match.".to_owned()));
        assert_eq!(proof(true, None), Proof::Owner);
        for code in CANCELS {
            assert_eq!(proof(false, error(code)), Proof::Cancelled);
        }
        assert_eq!(proof(false, error(-1)), Proof::Failed("No match.".into()));
        assert!(matches!(proof(false, None), Proof::Failed(_)));
    }

    fn silent() -> Retained<AnyObject> {
        let silent = context();
        // SAFETY: a plain `BOOL` property, set before the context is used.
        unsafe {
            let () = msg_send![&*silent, setInteractionNotAllowed: Bool::YES];
        }
        silent
    }

    fn answer(context: Retained<AnyObject>) -> Proof {
        let (tx, rx) = std::sync::mpsc::channel();
        evaluate(&context, "run a test", move |proof| tx.send(proof).unwrap());
        drop(context);
        rx.recv_timeout(Duration::from_secs(20)).unwrap()
    }

    #[test]
    fn macos_answers_and_never_lets_anyone_through_without_asking() {
        assert_ne!(answer(silent()), Proof::Owner);
    }

    #[test]
    fn a_prompt_let_go_is_over_and_asks_nothing_more() {
        let left = silent();
        drop(Prompt(left.clone()));
        let said = answer(left);
        assert_ne!(said, Proof::Owner);
        assert_ne!(said, answer(silent()), "it is over, not only kept silent");
    }

    #[test]
    fn staying_awake_starts_and_ends() {
        drop(Awake::start("tests"));
    }

    #[test]
    fn the_macs_input_and_lock_can_be_read() {
        assert!(idle() < Duration::MAX);
        assert!([true, false].contains(&locked()));
    }
}
