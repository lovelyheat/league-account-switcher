//! The tray icon and Start with Windows. The icon is there while the app runs: its menu switches
//! accounts without the list, and closing the window can leave the app running behind it.

use rune::login_item::{self, LoginItemOptions, LoginItemStatus};
use rune::{AppHandle, CloseResponse, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};
use switcher_core::list::{self, ListQuery, SortOrder};
use switcher_core::{AccountId, profile};

use crate::alerts::APP_NAME;
use crate::data::prefs::APP_ID;
use crate::switching::ListNotice;
use crate::{ICON_PNG, State};

/// What Windows passes when it starts the app at sign-in: show the tray icon and no window.
pub const START_ARG: &str = "--tray";
const OPEN: &str = "open";
const EXIT: &str = "exit";
const SWITCH: &str = "switch/";
/// A longer menu wouldn't fit most screens.
const MAX_ACCOUNTS: usize = 20;

/// The window and the tray icon, as the app drives them.
pub trait Shell: Send {
    fn open(&self);
    fn hide(&self);
    fn show_menu(&self, menu: &Menu);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub tooltip: String,
    pub items: Vec<TrayItem>,
}

pub struct System {
    window: AppHandle<State>,
    tray: Tray,
}

impl System {
    pub fn new(window: AppHandle<State>) -> Result<System, String> {
        let icon = TrayIcon::from_png_resized(ICON_PNG, 32).map_err(|e| e.to_string())?;
        let spec = TraySpec::new(APP_ID, APP_NAME, icon).tooltip(APP_NAME);
        let events = window.clone();
        let tray = Tray::new(spec, move |event| {
            let id = match event {
                TrayEvent::Activate { .. } => OPEN.to_owned(),
                TrayEvent::Menu(id) => id,
                _ => return,
            };
            events.update(move |s, tx| s.tray_picked(&id, tx));
        })
        .map_err(|e| e.to_string())?;
        Ok(System { window, tray })
    }
}

impl Shell for System {
    fn open(&self) {
        self.window.open();
    }

    fn hide(&self) {
        self.window.hide();
    }

    fn show_menu(&self, menu: &Menu) {
        self.tray.set_tooltip(menu.tooltip.as_str());
        self.tray.set_menu(menu.items.clone());
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartupStatus {
    Checking,
    Off,
    On,
    /// The person turned it off in Task Manager, which an app can't override.
    Blocked,
    Failed(String),
}

impl StartupStatus {
    pub fn problem(&self) -> Option<&str> {
        match self {
            StartupStatus::Blocked => Some(
                "Windows has this turned off. Turn League Account Switcher on in Task Manager, under Startup apps.",
            ),
            StartupStatus::Failed(e) => Some(e),
            _ => None,
        }
    }
}

/// Windows' list of apps to start at sign-in. Calls touch the registry, so they run off the UI
/// thread.
pub trait Startup: Send + Sync {
    fn status(&self) -> StartupStatus;
    fn set(&self, on: bool) -> StartupStatus;
}

/// This user's `Run` registry key.
pub struct RunKey;

impl RunKey {
    fn options() -> LoginItemOptions {
        LoginItemOptions::new().app_id(APP_ID).display_name(APP_NAME).arg(START_ARG)
    }

    fn from(status: LoginItemStatus) -> StartupStatus {
        match status {
            LoginItemStatus::Enabled => StartupStatus::On,
            LoginItemStatus::RequiresApproval => StartupStatus::Blocked,
            _ => StartupStatus::Off,
        }
    }
}

impl Startup for RunKey {
    /// An entry that is on is written again, so it follows the app to the folder a newer version
    /// was extracted into. Debug builds leave it alone.
    fn status(&self) -> StartupStatus {
        match RunKey::from(login_item::status_with(&RunKey::options())) {
            StartupStatus::On if !cfg!(debug_assertions) => self.set(true),
            status => status,
        }
    }

    fn set(&self, on: bool) -> StartupStatus {
        login_item::set_enabled_with(on, &RunKey::options()).map_or_else(
            |e| StartupStatus::Failed(format!("Couldn't change whether the app starts with Windows: {e}.")),
            RunKey::from,
        )
    }
}

/// Headless runs change nothing.
pub struct NoStartup;

impl Startup for NoStartup {
    fn status(&self) -> StartupStatus {
        StartupStatus::Off
    }

    fn set(&self, _: bool) -> StartupStatus {
        StartupStatus::Failed("Headless runs don't change what starts with Windows.".into())
    }
}

impl State {
    /// A background step is replacing sign-ins, so quitting now could stop it halfway.
    pub fn changing_sign_in(&self) -> bool {
        self.switcher.is_working() || self.add_job.is_busy() || self.save_job.is_busy()
    }

    fn tray_menu(&self) -> Menu {
        let current = profile::last_confirmed(&self.accounts);
        let mut items = vec![TrayItem::action(OPEN, "Open")];
        if !self.accounts.is_empty() {
            items.push(TrayItem::Separator);
        }
        let query = ListQuery { sort: SortOrder::LastUsed, ..ListQuery::default() };
        for &i in list::apply(&self.accounts, &query).iter().take(MAX_ACCOUNTS) {
            let a = &self.accounts[i];
            let region = a.region_code().map(|r| format!(" ({r})")).unwrap_or_default();
            let rank = if a.has_rank() { format!(", {}", a.ranked_solo.tier_and_division()) } else { String::new() };
            items.push(TrayItem::Check {
                id: format!("{SWITCH}{}", a.id.0),
                label: format!("{}{region}{rank}", a.display_name()),
                enabled: !self.changing_sign_in(),
                checked: current.is_some_and(|c| c.id == a.id),
            });
        }
        items.extend([TrayItem::Separator, TrayItem::action(EXIT, "Exit")]);
        let tooltip = current.map_or_else(|| APP_NAME.into(), |a| format!("{APP_NAME}: {}", a.display_name()));
        Menu { tooltip, items }
    }

    /// Hands the tray its menu when something in it changed.
    pub fn sync_tray(&mut self) {
        if self.shell.is_none() {
            return;
        }
        let menu = self.tray_menu();
        if self.tray_shown.as_ref() != Some(&menu)
            && let Some(shell) = &self.shell
        {
            shell.show_menu(&menu);
            self.tray_shown = Some(menu);
        }
    }

    /// Switching opens the window too: it may have a question to ask.
    pub fn tray_picked(&mut self, id: &str, tx: &mut Tx) {
        if id == EXIT && !self.changing_sign_in() {
            tx.quit();
            return;
        }
        if let Some(shell) = &self.shell {
            shell.open();
        }
        if id == EXIT {
            self.say_wait();
        } else if let Some(account) = id.strip_prefix(SWITCH) {
            let id = AccountId(account.into());
            // The menu may be older than the list.
            if self.account(&id).is_some() {
                self.show_accounts();
                self.start_switch(&id, tx);
            }
        }
    }

    fn say_wait(&mut self) {
        self.show_accounts();
        self.notice = Some(ListNotice::Failed("Wait for the sign-in change to finish before closing.".into()));
    }

    /// The window's close button: hide to the tray if asked to, else quit.
    pub fn close_requested(&mut self, tx: &mut Tx) -> CloseResponse {
        if self.changing_sign_in() {
            self.say_wait();
            return CloseResponse::Defer;
        }
        if self.prefs.values.keep_in_tray
            && let Some(shell) = &self.shell
        {
            shell.hide();
            if self.menu_open {
                self.close_menu(tx, false);
            }
            return CloseResponse::Defer;
        }
        // The tray keeps the app alive without a window, so closing has to end it.
        tx.quit();
        CloseResponse::Close
    }

    pub fn read_startup(&mut self) {
        let startup = self.startup.clone();
        self.startup_job.request((), move |()| startup.status());
    }

    pub fn set_startup(&mut self, on: bool) {
        let startup = self.startup.clone();
        self.startup_status = StartupStatus::Checking;
        self.startup_job.request((), move |()| startup.set(on));
    }
}

#[cfg(test)]
pub mod fake {
    use std::sync::{Arc, Mutex};

    use super::{Menu, Shell, Startup, StartupStatus};

    /// Records what the app asked of its window and tray.
    #[derive(Clone, Default)]
    pub struct Desk {
        pub calls: Arc<Mutex<Vec<&'static str>>>,
        pub menus: Arc<Mutex<Vec<Menu>>>,
    }

    impl Shell for Desk {
        fn open(&self) {
            self.calls.lock().unwrap().push("open");
        }

        fn hide(&self) {
            self.calls.lock().unwrap().push("hide");
        }

        fn show_menu(&self, menu: &Menu) {
            self.menus.lock().unwrap().push(menu.clone());
        }
    }

    /// Windows with the app allowed or blocked in Task Manager.
    pub struct Registry(pub Mutex<StartupStatus>, pub bool);

    impl Startup for Registry {
        fn status(&self) -> StartupStatus {
            self.0.lock().unwrap().clone()
        }

        fn set(&self, on: bool) -> StartupStatus {
            let next = match on {
                true if self.1 => StartupStatus::Blocked,
                true => StartupStatus::On,
                false => StartupStatus::Off,
            };
            *self.0.lock().unwrap() = next.clone();
            next
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes this user's real `Run` key, then removes the entry:
    /// `cargo test -p switcher-app the_run_key -- --ignored`.
    #[test]
    #[ignore]
    fn the_run_key_takes_and_drops_the_entry() {
        assert_eq!(RunKey.status(), StartupStatus::Off, "turn it off first: this test would remove it");
        assert_eq!(RunKey.set(true), StartupStatus::On);
        assert_eq!(RunKey.status(), StartupStatus::On);
        let query = std::process::Command::new("reg")
            .args(["query", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", APP_ID])
            .output()
            .unwrap();
        let entry = String::from_utf8_lossy(&query.stdout).into_owned();
        assert_eq!(RunKey.set(false), StartupStatus::Off);
        assert!(entry.trim_end().ends_with(".exe\" --tray"), "{entry}");
    }
}
