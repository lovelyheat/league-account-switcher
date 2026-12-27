//! Removing and switching saved profiles. Switch restores a profile's saved sign-in in
//! one click. A profile without one gets a first sign-in: Riot Client opens on its sign-in screen
//! and, once the person confirms the account, that sign-in is saved for next time. The app never
//! sees or stores a password.

use std::time::{SystemTime, UNIX_EPOCH};

use rune::{El, LiveRegion, Tx, col, row, text};
use switcher_core::profile;
use switcher_core::switch::{Ask, Begin, Mode, Outcome, Step};
use switcher_core::{Account, AccountId, list};

use crate::State;
use crate::data::sessions::{self, SessionStore};
use crate::riot;
use crate::ui::controls::{self, Tone, button};
use crate::ui::glyphs;
use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, CAPTION, LABEL, NAME, SMALL};

pub const PANEL: &str = "switch-panel";

pub type JobResult = (AccountId, Result<Option<riot::Switched>, riot::Stop>);

/// A result shown above the list: what was added, removed or confirmed, or why it wasn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListNotice {
    Done(String),
    Failed(String),
}

pub fn unix(at: SystemTime) -> i64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl State {
    pub fn account(&self, id: &AccountId) -> Option<&Account> {
        self.accounts.iter().find(|a| &a.id == id)
    }

    /// Saves `next` and only then shows it. Demo accounts are never written anywhere.
    pub(crate) fn commit(&mut self, next: Vec<Account>) -> Result<(), String> {
        if !self.accounts_are_demo {
            self.profiles.save(&next)?;
        }
        self.accounts = next;
        self.region = list::retain_region(self.region.take(), &self.accounts);
        self.dismiss_hidden_edits();
        Ok(())
    }

    pub fn ask_remove(&mut self, id: &AccountId, tx: &mut Tx) {
        self.renaming = None;
        self.removing = Some(id.clone());
        tx.focus(format!("remove/{}/keep", id.0), true);
    }

    pub fn keep(&mut self, tx: &mut Tx) {
        if let Some(id) = self.removing.take() {
            tx.focus(format!("remove/{}", id.0), true);
        }
    }

    pub fn confirm_remove(&mut self, tx: &mut Tx) {
        let Some(id) = self.removing.clone() else { return };
        let Some(name) = self.account(&id).map(Account::riot_id) else { return };
        // The running step may still save a sign-in for any profile, which would bring it back.
        if self.changing_sign_in() {
            self.notice =
                Some(ListNotice::Failed(format!("A sign-in is being changed. Remove {name} once that's done.")));
            return;
        }
        let next = self.accounts.iter().filter(|a| a.id != id).cloned().collect();
        let old_copy = if self.has_old_copy(&id) { format!(" {OLD_COPY}") } else { String::new() };
        let sessions = self.sessions.clone();
        match sessions.delete_with(&id, || self.commit(next)) {
            Ok(()) => {
                self.removing = None;
                self.switcher.forget(&id);
                self.notice = Some(ListNotice::Done(format!(
                    "Removed {name} and its saved sign-in from this app. The Riot account is unchanged.{old_copy}"
                )));
                tx.focus(if self.accounts.is_empty() { "add-first" } else { "add-account" }, true);
            }
            Err(e) => self.notice = Some(ListNotice::Failed(format!("{name} wasn't removed. {e}"))),
        }
    }

    /// Whether the earlier Windows app still holds a sign-in for this profile.
    pub fn has_old_copy(&self, id: &AccountId) -> bool {
        self.windows_app.as_ref().is_some_and(|dir| SessionStore::at(dir.join(sessions::DIR)).has(id))
    }

    /// The profile last switched to, which a switch saves the live sign-in against when Riot's
    /// file doesn't name its owner.
    fn current(&self) -> Option<AccountId> {
        profile::last_confirmed(&self.accounts).map(|a| a.id.clone())
    }

    pub fn has_sign_in(&self, id: &AccountId) -> bool {
        self.sessions.has(id)
    }

    /// A saved sign-in Riot Client still took the last time it was tried.
    pub fn can_restore(&self, id: &AccountId) -> bool {
        self.has_sign_in(id) && !self.account(id).is_some_and(|a| a.sign_in_rejected)
    }

    pub fn start_switch(&mut self, id: &AccountId, tx: &mut Tx) {
        if self.add_job.is_busy() || self.save_job.is_busy() {
            return;
        }
        self.busy_with = None;
        let mode = if self.can_restore(id) { Mode::Restore } else { Mode::SignIn };
        match self.switcher.begin(id, mode) {
            Begin::Start => {
                self.renaming = None;
                self.removing = None;
                (self.switch_error, self.consent) = (None, riot::Consent::default());
                self.request_switch();
                tx.focus(PANEL, false);
            }
            Begin::AlreadyOpen => {}
            Begin::Busy => self.busy_with = Some(id.clone()),
        }
    }

    /// Starts the background step for the open flow: restoring its saved sign-in, or clearing
    /// Riot Client's sign-in for a new one.
    fn request_switch(&mut self) {
        let Some(flow) = self.switcher.flow() else { return };
        let (mode, target) = (flow.mode, flow.target.clone());
        let Some(account) = self.account(&target).cloned() else { return };
        let (host, launcher, store) = (self.riot.clone(), self.launcher.clone(), self.sessions.clone());
        let accounts = self.accounts.clone();
        let current = self.current();
        let (path, launch) = (self.prefs.values.riot_client_path.clone(), self.prefs.values.launch_target);
        let consent = self.consent.clone();
        self.switch_job.request((), move |()| {
            let riot = riot::Riot {
                host: &*host,
                launcher: &*launcher,
                store: &store,
                accounts: &accounts,
                timing: riot::Timing::default(),
                progress: &|_| {},
            };
            let result = match mode {
                Mode::Restore => riot.switch(&account, current.as_ref(), launch, path.as_deref(), &consent).map(Some),
                Mode::SignIn => riot.fresh_sign_in(current.as_ref(), path.as_deref(), &consent).map(|()| None),
            };
            (target, result)
        });
    }

    /// Lands a background step. A restore marks the account as switched to and records its PUUID.
    pub fn land_switch(
        &mut self,
        id: &AccountId,
        result: Result<Option<riot::Switched>, riot::Stop>,
        now: SystemTime,
    ) -> bool {
        let outcome = match result {
            Ok(Some(switched)) => {
                let mut next = self.accounts.clone();
                if let Some(a) = next.iter_mut().find(|a| &a.id == id) {
                    a.last_switched_at = Some(unix(now));
                    a.puuid = a.puuid.take().or(switched.puuid.clone());
                    let name = a.riot_id();
                    if let Err(e) = self.commit(next) {
                        self.notice = Some(ListNotice::Failed(e));
                    } else {
                        self.notice = Some(ListNotice::Done(format!("Switched to {name}. Riot Client is starting.")));
                    }
                }
                if self.live.is_some() {
                    self.watch = Some(crate::syncing::Watch::new(id.clone(), &switched, unix(now)));
                    self.next_probe = None;
                }
                Outcome::Done
            }
            Ok(None) => {
                self.watch = None;
                Outcome::SignIn
            }
            Err(riot::Stop::Ask(ask)) => Outcome::Ask(ask),
            Err(riot::Stop::Failed(e)) => Outcome::Failed(e),
            Err(riot::Stop::NoSignIn) => {
                Outcome::Failed("This account has no saved sign-in yet. Use Sign in to save one.".into())
            }
        };
        self.switcher.settle(id, outcome)
    }

    /// The person agreed to the question: run the same step again with that answer.
    pub fn agree(&mut self) {
        let Some((ask, _)) = self.switcher.agree() else { return };
        match ask {
            Ask::CloseMatch => self.consent.close_match = true,
            Ask::ReplaceUnsaved { puuid } => self.consent.discard = Some(puuid),
            Ask::Restart => self.consent.restart = true,
        }
        self.request_switch();
    }

    pub fn retry_switch(&mut self) {
        if self.switcher.retry().is_some() {
            self.request_switch();
        }
    }

    /// The saved sign-in no longer works: sign in fresh and save the new one.
    pub fn sign_in_again(&mut self) {
        if self.switcher.sign_in_again() {
            self.request_switch();
        }
    }

    pub fn wrong_account(&mut self) {
        self.switcher.wrong_account();
    }

    pub fn cancel_switch(&mut self, tx: &mut Tx) {
        let target = self.switcher.target().cloned();
        if !self.switcher.cancel() {
            return;
        }
        (self.busy_with, self.switch_error) = (None, None);
        if let Some(id) = target {
            tx.focus(format!("switch/{}", id.0), true);
        }
    }

    /// The person says Riot Client is signed in as the target. Saves that sign-in, encrypted,
    /// against the target, and only once that is saved does the flow close.
    pub fn confirm_switch(&mut self, now: SystemTime, tx: &mut Tx) {
        let Some(id) = self.switcher.confirmable().cloned() else { return };
        match self.save_live_sign_in(&id, now) {
            Ok(name) => {
                self.switcher.finish();
                (self.busy_with, self.switch_error) = (None, None);
                self.notice = Some(ListNotice::Done(format!(
                    "Saved the sign-in for {name}. Switch now signs in with one click."
                )));
                tx.focus(format!("switch/{}", id.0), true);
            }
            Err(e) => self.switch_error = Some(e),
        }
    }

    fn save_live_sign_in(&mut self, id: &AccountId, now: SystemTime) -> Result<String, String> {
        let riot = riot::Riot {
            host: &*self.riot,
            launcher: &*self.launcher,
            store: &self.sessions,
            accounts: &self.accounts,
            timing: riot::Timing { timeout: std::time::Duration::from_secs(2), ..riot::Timing::default() },
            progress: &|_| {},
        };
        let (session, info) = riot.capture()?;
        let target = self.account(id).ok_or("This profile was removed.")?;
        let name = target.riot_id();
        // Riot's file must say whose it is: the person's word alone could file it wrongly for good.
        let Some(p) = &info.puuid else {
            return Err("Riot Client's sign-in doesn't say whose it is yet. Wait for its home screen, then confirm again. Nothing was saved.".into());
        };
        {
            if let Some(other) = self
                .accounts
                .iter()
                .find(|a| &a.id != id && a.puuid.as_deref().is_some_and(|q| q.eq_ignore_ascii_case(p)))
            {
                return Err(format!("Riot Client is signed in as {}, not {name}. Nothing was saved.", other.riot_id()));
            }
            if target.puuid.as_deref().is_some_and(|q| !q.eq_ignore_ascii_case(p)) {
                return Err(format!("Riot Client is signed in to another account, not {name}. Nothing was saved."));
            }
        }
        let mut next = self.accounts.clone();
        if let Some(a) = next.iter_mut().find(|a| &a.id == id) {
            a.last_switched_at = Some(unix(now));
            a.puuid = a.puuid.take().or(info.puuid);
            a.sign_in_rejected = false;
        }
        let sessions = self.sessions.clone();
        sessions.save_with(id, &session, || self.commit(next))?;
        Ok(name)
    }

    /// Copies the Windows app's profiles and their encrypted sign-ins. Its files are only read.
    /// Profiles already here, by id, Riot ID or PUUID, are skipped.
    pub fn import_windows_app(&mut self, now: SystemTime) {
        let Some(dir) = self.windows_app.clone() else { return };
        self.notice = Some(match self.import_from(&dir, now) {
            Ok((0, _)) => ListNotice::Done("Nothing new to import from the Windows app.".into()),
            Ok((n, signed)) => ListNotice::Done(format!(
                "Imported {n} account{} from the Windows app, {signed} with a saved sign-in.",
                if n == 1 { "" } else { "s" }
            )),
            Err(e) => ListNotice::Failed(e),
        });
    }

    fn import_from(&mut self, dir: &std::path::Path, now: SystemTime) -> Result<(usize, usize), String> {
        use rune::rune_json::{self, Value};
        let text = std::fs::read_to_string(dir.join("accounts.json"))
            .map_err(|e| format!("Couldn't read the Windows app's accounts: {e}."))?;
        let root =
            rune_json::parse_owned(&text).map_err(|_| "The Windows app's accounts file isn't readable.".to_owned())?;
        let records = root.as_array().ok_or("The Windows app's accounts file isn't readable.")?;
        let mut next = self.accounts.clone();
        let mut copied = Vec::new();
        let added_before = next.len();
        for r in records {
            let field = |k: &str| r.get(k).and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
            let (Some(id), Some(name), Some(tag)) = (field("Id"), field("GameName"), field("TagLine")) else {
                continue;
            };
            let id = AccountId(id.to_owned());
            let puuid = field("Puuid").filter(|p| switcher_core::session::is_guid(p)).map(str::to_owned);
            let fold = |s: &str| s.to_lowercase();
            let taken = next.iter().any(|a| {
                a.id == id
                    || (fold(&a.game_name) == fold(name) && fold(&a.tag_line) == fold(tag))
                    || (puuid.is_some() && a.puuid.as_deref().map(fold) == puuid.as_deref().map(fold))
            });
            if taken {
                continue;
            }
            let mut a = profile::Validated {
                game_name: name.to_owned(),
                tag_line: tag.to_owned(),
                region: field("Region").and_then(switcher_core::region::known).unwrap_or_default(),
                alias: field("Alias").map(str::to_owned),
            }
            .into_account(id.clone(), unix(now));
            a.puuid = puuid;
            let (today, _) = crate::clock::local_day(now, &self.zone);
            if let Some((_, _, details)) = crate::syncing::windows_details(r, today) {
                switcher_core::sync::apply(&mut a, &details);
            }
            if let Ok(sealed) = std::fs::read(dir.join("sessions").join(format!("{}.bin", id.0)))
                && self.sessions.import_sealed(&id, &sealed).is_ok()
            {
                copied.push(id.clone());
            }
            next.push(a);
        }
        let added = next.len() - added_before;
        if added > 0 {
            self.commit(next).inspect_err(|_| {
                for id in &copied {
                    self.sessions.delete(id).ok();
                }
            })?;
        }
        Ok((added, copied.len()))
    }

    /// Escape closes whatever is open on the list, innermost first.
    pub fn escape_list(&mut self, tx: &mut Tx) {
        if self.removing.is_some() {
            self.keep(tx);
        } else if self.renaming.is_some() {
            self.cancel_rename(tx);
        } else if self.add.open {
            self.cancel_add(tx);
        } else if self.switcher.flow().is_some() {
            self.cancel_switch(tx);
        }
    }

    pub fn open_clients_settings(&mut self, tx: &mut Tx) {
        self.open_advanced("riot-path", tx);
    }
}

const OLD_COPY: &str =
    r"The older Windows app still has its own copy of the sign-in, in %LOCALAPPDATA%\LeagueAccountSwitcher.";

/// The card's actions while removal waits for a yes. Cancel comes first and has focus.
pub fn remove_strip(a: &Account, has_sign_in: bool, has_old_copy: bool, t: &Theme) -> El {
    let what = if has_sign_in { "the profile and its saved sign-in" } else { "the profile" };
    let mut body = format!(
        "This removes {what} from this app. It doesn't sign you out of Riot Client or change your Riot account."
    );
    if has_old_copy {
        body = format!("{body} {OLD_COPY}");
    }
    col()
        .key(format!("remove/{}/confirm", a.id.0))
        .role("group")
        .label(format!("Remove {}?", a.riot_id()))
        .w_full()
        .gap(6.0)
        .child(text(format!("Remove {}?", a.riot_id())).font(LABEL).color(t.text).wrap())
        .child(text(body).font(CAPTION).color(t.text_dim).wrap())
        .child(
            row()
                .pt(4.0)
                .gap(8.0)
                .flex_wrap()
                .child(
                    button(format!("remove/{}/keep", a.id.0), "Cancel", Tone::Secondary, true, t).on_press(State::keep),
                )
                .child(
                    button(format!("remove/{}/yes", a.id.0), "Remove", Tone::Danger, true, t)
                        .on_press(State::confirm_remove),
                ),
        )
}

fn ask_text(ask: &Ask, who: &str) -> (String, &'static str) {
    match ask {
        Ask::CloseMatch => (
            "A League match is running. Switching closes the game, which counts as leaving the match.".into(),
            "Close game and switch",
        ),
        Ask::ReplaceUnsaved { .. } => (
            format!(
                "Riot Client is signed in to an account that isn't saved here. Switching to {who} replaces that sign-in, so you'd need to sign in to it again. To keep it, cancel and add it first."
            ),
            "Switch anyway",
        ),
        Ask::Restart => {
            (format!("Riot Client is already signed in as {who}. Switching closes and reopens it."), "Restart")
        }
    }
}

/// What the open switch is doing, or what it needs from the person.
pub fn switch_panel(s: &State, t: &Theme) -> Option<El> {
    let flow = s.switcher.flow()?;
    let a = s.account(&flow.target)?;
    let who = a.riot_id();
    let mut ask_button = None;
    let (live, body, error) = match &flow.step {
        Step::Working if flow.mode == Mode::Restore => (
            "Switching",
            "Saving the current sign-in, closing Riot and League, restoring this account's sign-in and starting Riot Client.".to_owned(),
            None,
        ),
        Step::Working => (
            "Preparing",
            "Saving the current sign-in, closing Riot and League and opening Riot Client on its sign-in screen.".to_owned(),
            None,
        ),
        Step::Ask(ask) => {
            let (body, button) = ask_text(ask, &who);
            ask_button = Some(button);
            ("Needs your OK", body, None)
        }
        Step::SignIn => (
            "Waiting for you",
            format!("In Riot Client, sign in as {who} with \"Stay signed in\" checked. Once the Riot Client home screen shows, confirm here to save the sign-in."),
            None,
        ),
        Step::WrongAccount => (
            "Not saved",
            format!("Nothing was saved. In Riot Client, sign out, sign in as {who} with \"Stay signed in\" checked, then confirm here."),
            None,
        ),
        Step::Failed(e) => ("Didn't switch", "Nothing was started.".to_owned(), Some(e.clone())),
    };
    let mut panel = col()
        .key(PANEL)
        .role("region")
        .label(format!("Switching to {}", a.title()))
        .w_full()
        .px(20.0)
        .py(14.0)
        .gap(10.0)
        .fill(t.surface_selected)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.accent)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .child(
                    text(format!("Switching to {}", a.title()))
                        .role("heading")
                        .font(LABEL)
                        .color(t.text)
                        .shrink()
                        .truncate(),
                )
                .child(
                    controls::pill(live.to_uppercase(), crate::ui::typeface::PILL, t.accent_soft, t.text)
                        .key("switch/live"),
                ),
        )
        .child(text(body).key("switch/status").font(CAPTION).color(t.text_dim).wrap().live_region(LiveRegion::Polite));
    for e in [error.as_ref(), s.switch_error.as_ref()].into_iter().flatten() {
        panel = panel.child(text(e.clone()).key("switch/error").role("alert").font(CAPTION).color(t.error).wrap());
    }
    if let Some(other) = s.busy_with.as_ref().and_then(|id| s.account(id)) {
        let msg = format!("Finish or cancel this switch before switching to {}.", other.title());
        panel = panel
            .child(text(msg).key("switch/busy").font(CAPTION).color(t.error).wrap().live_region(LiveRegion::Polite));
    }
    let mut actions = row().gap(8.0).flex_wrap().items_center();
    if let Some(label) = ask_button {
        actions = actions.child(button("switch/agree", label, Tone::Primary, true, t).on_press(State::agree));
    }
    if s.switcher.confirmable().is_some() {
        actions = actions
            .child(
                button("switch/confirm", "Confirm sign-in", Tone::Primary, true, t)
                    .label(format!("Confirm sign-in as {who}"))
                    .on_press(|s: &mut State, tx: &mut Tx| s.confirm_switch(tx.wall_time(), tx)),
            )
            .child(
                button("switch/wrong", "It shows another account", Tone::Secondary, true, t)
                    .on_press(State::wrong_account),
            );
    }
    if matches!(flow.step, Step::Failed(_)) {
        actions =
            actions.child(button("switch/retry", "Try again", Tone::Primary, true, t).on_press(State::retry_switch));
        if flow.mode == Mode::Restore {
            actions = actions.child(
                button("switch/sign-in", "Sign in again", Tone::Secondary, true, t).on_press(State::sign_in_again),
            );
        }
        actions = actions.child(
            button("switch/settings", "Open settings", Tone::Secondary, true, t).on_press(State::open_clients_settings),
        );
    }
    if !s.switcher.is_working() {
        actions =
            actions.child(button("switch/cancel", "Cancel", Tone::Secondary, true, t).on_press(State::cancel_switch));
    }
    Some(panel.child(actions))
}

pub fn empty_state(s: &State, t: &Theme) -> El {
    let blocked = s.profiles.is_blocked();
    let mut c = col()
        .key("empty")
        .w_full()
        .py(40.0)
        .px(12.0)
        .gap(10.0)
        .items_center()
        .child(rune::icon(&glyphs::USERS, 36.0).color(t.text_faint).a11y_hidden())
        .child(text("No saved accounts yet").font(NAME).color(t.text))
        .child(
            text("Sign in to Riot Client and add the account to switch to it in one click.")
                .font(BODY)
                .color(t.text_dim)
                .align(rune::Align::Center)
                .wrap()
                .max_w(420.0),
        );
    if !blocked && !s.add.open {
        let mut actions = row().gap(8.0).flex_wrap().child(
            controls::icon_text_button("add-first", &glyphs::PLUS, "Add account", Tone::Primary, true, t)
                .on_press(State::open_add),
        );
        if s.windows_app.is_some() {
            actions = actions.child(
                controls::icon_text_button(
                    "import",
                    &glyphs::IMPORT,
                    "Import from the Windows app",
                    Tone::Secondary,
                    true,
                    t,
                )
                .on_press(|s: &mut State, tx: &mut Tx| s.import_windows_app(tx.wall_time())),
            );
        }
        c = c.child(actions);
    }
    c
}

pub fn notice(s: &State, t: &Theme) -> Option<El> {
    let (msg, ok) = match s.notice.as_ref()? {
        ListNotice::Done(m) => (m, true),
        ListNotice::Failed(m) => (m, false),
    };
    Some(
        text(msg.clone())
            .key("list-notice")
            .font(SMALL)
            .color(if ok { t.ok } else { t.error })
            .wrap()
            .px(20.0)
            .pb(10.0)
            .live_region(if ok { LiveRegion::Polite } else { LiveRegion::Assertive }),
    )
}
