//! macOS slows down the timers of an app nobody is looking at (App Nap).
//! Watching is exactly what WatchMe does while nobody looks, so it declares an
//! activity for as long as something is watched. The Mac may still sleep.

#[cfg(target_os = "macos")]
pub fn keep_awake(awake: bool) {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};
    use std::cell::RefCell;

    type Activity = Retained<ProtocolObject<dyn NSObjectProtocol>>;
    thread_local! {
        // Only touched from the main thread.
        static ACTIVITY: RefCell<Option<Activity>> = const { RefCell::new(None) };
    }

    ACTIVITY.with_borrow_mut(|activity| {
        let info = NSProcessInfo::processInfo();
        match (awake, activity.take()) {
            (true, None) => {
                *activity = Some(info.beginActivityWithOptions_reason(
                    NSActivityOptions::UserInitiatedAllowingIdleSystemSleep,
                    ns_string!("Watching processes"),
                ));
            }
            // SAFETY: the token comes from beginActivityWithOptions_reason.
            (false, Some(started)) => unsafe { info.endActivity(&started) },
            (_, unchanged) => *activity = unchanged,
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn keep_awake(_awake: bool) {}
