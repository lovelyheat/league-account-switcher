//! Solo/Duo decay alerts as silent system notifications. Setting them up registers the app's
//! notification identity under the current user, so it happens only when the person turns alerts
//! on or sends a test, never at startup.

use std::time::Duration;

use switcher_core::reminder::REMINDER_TITLE;

use crate::data::prefs::APP_ID;

pub const APP_NAME: &str = "League Account Switcher (Rune prototype)";
const GROUP: &str = "decay-alerts";
/// How often an open window looks for accounts about to decay while alerts are on.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Toast {
    pub id: &'static str,
    pub title: String,
    pub body: String,
}

impl Toast {
    pub fn reminder(body: String) -> Toast {
        Toast { id: "decay-reminder", title: REMINDER_TITLE.into(), body }
    }

    pub fn test() -> Toast {
        Toast {
            id: "decay-test",
            title: format!("{REMINDER_TITLE} (test)"),
            body: "Decay alerts are set up. A real reminder names the account that may lose LP. This test doesn't count toward the daily limit.".into(),
        }
    }
}

pub trait Notifier {
    fn set_up(&self) -> Result<(), String>;
    fn post(&self, toast: &Toast) -> bool;
}

/// Toasts under the app's own `AppUserModelID`, silent and grouped.
pub struct System;

impl Notifier for System {
    fn set_up(&self) -> Result<(), String> {
        rune_notify::register(&rune_notify::Identity::new(APP_ID, APP_NAME))?;
        if rune_notify::available() { Ok(()) } else { Err("Windows notifications aren't available here.".into()) }
    }

    fn post(&self, toast: &Toast) -> bool {
        rune_notify::post(
            &rune_notify::Notification::new(toast.id, toast.title.as_str())
                .body(toast.body.as_str())
                .group(GROUP)
                .sound(false),
        )
    }
}

/// Headless renders and scripted runs post nothing and register nothing.
pub struct Offline;

impl Notifier for Offline {
    fn set_up(&self) -> Result<(), String> {
        Err("Notifications are off in headless runs.".into())
    }

    fn post(&self, _: &Toast) -> bool {
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotifyStatus {
    NotSetUp,
    Ready,
    Failed(String),
}

#[cfg(test)]
pub mod fake {
    use std::cell::RefCell;

    use super::{Notifier, Toast};

    #[derive(Default)]
    pub struct Recorder {
        pub set_ups: RefCell<usize>,
        pub posted: RefCell<Vec<Toast>>,
    }

    impl Notifier for std::rc::Rc<Recorder> {
        fn set_up(&self) -> Result<(), String> {
            *self.set_ups.borrow_mut() += 1;
            Ok(())
        }

        fn post(&self, toast: &Toast) -> bool {
            self.posted.borrow_mut().push(toast.clone());
            true
        }
    }
}
