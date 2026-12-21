//! Adding an account without typing it in. While the panel is open the app watches Riot Client
//! and League Client for the signed-in account and Riot's sign-in file for a "Stay signed in"
//! sign-in, the same probe that syncs details. Only a sign-in file that names its PUUID can be
//! saved, and only while no client is signed in as someone else. Another account can be signed in
//! from a clean Riot Client sign-in screen, as Switch's first sign-in does. The app never sees or
//! stores a password.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{El, LiveRegion, TextEdit, Tx, col, row, text, text_input};
use switcher_core::session::{Secret, SessionInfo};
use switcher_core::switch::Ask;
use switcher_core::sync::{self, Snapshot};
use switcher_core::{Account, AccountId, profile};

use crate::riot::live::Live;
use crate::switching::{ListNotice, unix};
use crate::ui::controls::{self, Tone, button};
use crate::ui::theme::Theme;
use crate::ui::typeface::{BODY, CAPTION, LABEL, NAME, SMALL};
use crate::{State, data::store, riot};

/// What the last probe saw: the running clients and who Riot's sign-in file belongs to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    pub live: Live,
    pub file: SessionInfo,
}

/// Opening a clean Riot Client sign-in screen for another account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Opening {
    #[default]
    Idle,
    Working,
    Ask(Ask),
    Opened,
    Failed(String),
}

#[derive(Default)]
pub struct AddFlow {
    pub open: bool,
    /// Moves on whenever earlier probes stop counting: the panel opening or a clean sign-in.
    pub generation: u32,
    pub seen: Option<Seen>,
    pub alias: TextEdit,
    pub error: Option<String>,
    pub opening: Opening,
    pub saving: bool,
    pub consent: riot::Consent,
}

impl AddFlow {
    fn busy(&self) -> bool {
        self.saving || self.opening == Opening::Working
    }
}

/// The account whose sign-in Riot's file holds, ready to save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub puuid: String,
    pub snapshot: Snapshot,
    pub existing: Option<AccountId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Detection {
    Unavailable,
    Looking,
    Ready(Candidate),
    /// A sign-in is saved, but nothing yet says whose.
    Unnamed,
    /// Riot Client is signed in to an account whose sign-in isn't on disk.
    NotSaved,
    Nothing,
}

/// A save's capture, tagged with the panel generation it was started in.
pub type Captured = (u32, Candidate, Result<Secret, String>);

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Reads the probe. The sign-in file decides whose sign-in would be saved and the clients only
/// name it, so a file without a PUUID, or one Riot Client disagrees with, is never offered.
pub fn detect(seen: &Seen, accounts: &[Account]) -> Detection {
    let signed_in = seen.live.riot_client.as_ref().filter(|l| l.signed_in);
    if !seen.file.has_session {
        return if signed_in.is_some() { Detection::NotSaved } else { Detection::Nothing };
    }
    let Some(puuid) = seen.file.puuid.clone() else { return Detection::Unnamed };
    if signed_in.is_some_and(|l| l.puuid.as_deref().is_none_or(|p| !same(p, &puuid))) {
        return Detection::NotSaved;
    }
    let snapshot = seen.live.snapshot.as_ref().filter(|s| same(&s.puuid, &puuid));
    let by_puuid = accounts.iter().find(|a| a.puuid.as_deref().is_some_and(|p| same(p, &puuid)));
    let by_name = || {
        let s = snapshot?;
        accounts.iter().find(|a| {
            a.puuid.is_none() && same(&a.game_name, s.game_name.trim()) && same(&a.tag_line, s.tag_line.trim())
        })
    };
    let existing = by_puuid.or_else(by_name).map(|a| a.id.clone());
    match snapshot {
        Some(s) if existing.is_some() || !s.game_name.trim().is_empty() => {
            Detection::Ready(Candidate { puuid, snapshot: s.clone(), existing })
        }
        _ if existing.is_some() => {
            let snapshot = Snapshot { puuid: puuid.clone(), region: seen.file.region.clone(), ..Snapshot::default() };
            Detection::Ready(Candidate { puuid, snapshot, existing })
        }
        _ => Detection::Unnamed,
    }
}

impl State {
    pub fn detection(&self) -> Detection {
        match &self.add.seen {
            Some(seen) => detect(seen, &self.accounts),
            None if self.live.is_none() => Detection::Unavailable,
            None => Detection::Looking,
        }
    }

    pub fn open_add(&mut self, tx: &mut Tx) {
        if self.profiles.is_blocked() {
            return;
        }
        self.removing = None;
        let generation = self.add.generation.wrapping_add(1);
        self.add = AddFlow { open: true, generation, ..AddFlow::default() };
        self.next_probe = None;
        self.schedule_probe(tx.wall_time(), tx);
        tx.focus("add-form", false);
    }

    pub fn cancel_add(&mut self, tx: &mut Tx) {
        if self.add.busy() {
            return;
        }
        self.add = AddFlow { generation: self.add.generation, ..AddFlow::default() };
        tx.focus(if self.accounts.is_empty() { "add-first" } else { "add-account" }, true);
    }

    /// Lands a probe taken while the panel was open. A different sign-in clears what was typed
    /// for the last one; a file that couldn't be read leaves nothing to save.
    pub fn land_seen(&mut self, generation: u32, live: &Live, file: Option<SessionInfo>) -> bool {
        if !self.add.open || generation != self.add.generation {
            return false;
        }
        let seen = file.map(|file| Seen { live: live.clone(), file });
        if self.add.seen.as_ref() == seen.as_ref() {
            return false;
        }
        let owner = |s: Option<&Seen>| s.and_then(|s| s.file.puuid.clone()).map(|p| p.to_ascii_lowercase());
        if owner(self.add.seen.as_ref()) != owner(seen.as_ref()) {
            self.add.alias = TextEdit::default();
            self.add.error = None;
        }
        self.add.seen = seen;
        true
    }

    /// Reads the sign-in file again in the background and saves it if it still belongs to the
    /// detected account.
    pub fn save_detected(&mut self) {
        if self.add.busy() || self.save_job.is_busy() {
            return;
        }
        let Detection::Ready(found) = self.detection() else { return };
        let alias = self.add.alias.text.trim();
        if alias.chars().count() > profile::ALIAS_MAX || alias.chars().any(char::is_control) {
            self.add.error = Some(format!("Keep the nickname to {} characters or fewer.", profile::ALIAS_MAX));
            return;
        }
        self.add.saving = true;
        self.add.error = None;
        let (host, launcher, store) = (self.riot.clone(), self.launcher.clone(), self.sessions.clone());
        let generation = self.add.generation;
        self.save_job.request((), move |()| {
            let riot = riot::Riot {
                host: &*host,
                launcher: &*launcher,
                store: &store,
                accounts: &[],
                timing: riot::Timing { timeout: Duration::from_secs(2), ..riot::Timing::default() },
                progress: &|_| {},
            };
            let captured = riot.capture().and_then(|(session, info)| match info.puuid {
                Some(p) if same(&p, &found.puuid) => Ok(session),
                _ => Err("The signed-in account changed. Check the details, then save again.".to_owned()),
            });
            (generation, found, captured)
        });
    }

    pub fn land_saved(&mut self, (generation, found, captured): Captured, now: SystemTime, tx: &mut Tx) -> bool {
        if !self.add.open || generation != self.add.generation {
            return false;
        }
        self.add.saving = false;
        match captured.and_then(|session| self.save_candidate(&found, session, now)) {
            Ok((id, message)) => {
                self.add = AddFlow { generation, ..AddFlow::default() };
                self.notice = Some(ListNotice::Done(message));
                tx.focus(format!("switch/{}", id.0), true);
            }
            Err(e) => {
                self.add.error = Some(e);
                self.next_probe = None;
            }
        }
        true
    }

    /// Saves the sign-in, encrypted, and the account's details. An account already saved gets the
    /// new sign-in and keeps its nickname unless a new one is given.
    fn save_candidate(
        &mut self,
        found: &Candidate,
        session: Secret,
        now: SystemTime,
    ) -> Result<(AccountId, String), String> {
        let mut next = self.accounts.clone();
        let id = match &found.existing {
            Some(id) => id.clone(),
            None => {
                let nanos = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
                let id = store::new_id(&next, nanos);
                let s = &found.snapshot;
                let draft = profile::Validated {
                    game_name: s.game_name.trim().into(),
                    tag_line: s.tag_line.trim().into(),
                    region: s.region.clone().or(session.info().region).unwrap_or_default(),
                    alias: None,
                };
                next.push(draft.into_account(id.clone(), unix(now)));
                id
            }
        };
        let a = next.iter_mut().find(|a| a.id == id).ok_or("This profile was removed.")?;
        if !found.snapshot.game_name.is_empty() {
            sync::apply(a, &Snapshot { fetched_at: unix(now), ..found.snapshot.clone() });
        }
        a.puuid = Some(found.puuid.clone());
        a.last_switched_at = Some(unix(now));
        a.sign_in_rejected = false;
        let alias = self.add.alias.text.trim();
        if !alias.is_empty() {
            a.alias = Some(alias.to_owned());
        }
        let name = a.riot_id();
        let previous = self.sessions.load(&id)?;
        self.sessions.save(&id, &session)?;
        if let Err(e) = self.commit(next) {
            let restored = match previous {
                Some(p) => self.sessions.save(&id, &p),
                None => self.sessions.delete(&id),
            };
            return Err(match restored {
                Ok(()) => e,
                Err(r) => format!("{e} The previous sign-in couldn't be put back: {r}"),
            });
        }
        self.request_icons();
        let message = if found.existing.is_some() {
            format!("Updated the saved sign-in for {name}.")
        } else {
            format!("Saved {name}. Switch now signs in with one click.")
        };
        Ok((id, message))
    }

    /// Saves the current sign-in to the profile it provably belongs to, closes the clients and
    /// opens Riot Client on a clean sign-in screen, without signing the current account out. A
    /// sign-in no profile owns is only dropped after the person agrees.
    pub fn open_clean_sign_in(&mut self) {
        if self.add.busy() || self.add_job.is_busy() || self.switcher.is_working() {
            return;
        }
        self.add.opening = Opening::Working;
        self.add.error = None;
        let (host, launcher, store) = (self.riot.clone(), self.launcher.clone(), self.sessions.clone());
        let accounts = self.accounts.clone();
        let path = self.prefs.values.riot_client_path.clone();
        let consent = self.add.consent.clone();
        self.add_job.request((), move |()| {
            let riot = riot::Riot {
                host: &*host,
                launcher: &*launcher,
                store: &store,
                accounts: &accounts,
                timing: riot::Timing::default(),
                progress: &|_| {},
            };
            riot.fresh_sign_in(None, path.as_deref(), &consent)
        });
    }

    pub fn land_clean_sign_in(&mut self, result: Result<(), riot::Stop>) -> bool {
        if !self.add.open {
            return false;
        }
        self.add.opening = match result {
            Ok(()) => {
                let generation = self.add.generation.wrapping_add(1);
                self.add = AddFlow { open: true, generation, ..AddFlow::default() };
                self.next_probe = None;
                Opening::Opened
            }
            Err(riot::Stop::Ask(ask)) => Opening::Ask(ask),
            Err(riot::Stop::Failed(e)) => Opening::Failed(e),
            Err(riot::Stop::NoSignIn) => Opening::Failed("Riot Client couldn't be prepared.".into()),
        };
        true
    }

    pub fn agree_clean_sign_in(&mut self) {
        let Opening::Ask(ask) = &self.add.opening else { return };
        match ask {
            Ask::CloseMatch => self.add.consent.close_match = true,
            Ask::ReplaceUnsaved { puuid } => self.add.consent.discard = Some(puuid.clone()),
            Ask::Restart => self.add.consent.restart = true,
        }
        self.add.opening = Opening::Idle;
        self.open_clean_sign_in();
    }

    pub fn keep_current_sign_in(&mut self) {
        self.add.opening = Opening::Idle;
        self.add.consent = riot::Consent::default();
    }
}

fn status(d: &Detection, s: &State) -> &'static str {
    match d {
        Detection::Unavailable => "Riot Client can't be read here.",
        Detection::Looking => "Looking for a signed-in Riot account…",
        Detection::Ready(c) if c.existing.is_some() => "Already saved. Saving updates its sign-in and details.",
        Detection::Ready(c) if c.snapshot.rank.is_some() => "Ready to save.",
        Detection::Ready(_) => "Ready to save. Solo/Duo rank fills in once League Client opens.",
        Detection::Unnamed => {
            "Found a saved sign-in. Waiting for Riot Client to say whose it is; open it if it's closed."
        }
        Detection::NotSaved => {
            "Riot Client is signed in without \"Stay signed in\", so there's nothing to save. Choose Sign in to another account and sign in again with it checked."
        }
        Detection::Nothing if s.add.opening == Opening::Opened => {
            "Riot Client is open on its sign-in screen. Waiting for you to sign in."
        }
        Detection::Nothing => "Waiting for a Riot Client sign-in.",
    }
}

fn found_card(c: &Candidate, s: &State, t: &Theme) -> El {
    let existing = c.existing.as_ref().and_then(|id| s.account(id));
    let name = match existing {
        Some(a) if c.snapshot.game_name.is_empty() => a.riot_id(),
        _ => format!("{}#{}", c.snapshot.game_name.trim(), c.snapshot.tag_line.trim()),
    };
    let region = c.snapshot.region.clone().or_else(|| existing.and_then(Account::region_code));
    let mut facts: Vec<String> = region.iter().cloned().collect();
    if let Some(level) = c.snapshot.level.or(existing.and_then(|a| a.summoner_level)) {
        facts.push(format!("Lv. {level}"));
    }
    if let Some(rank) = &c.snapshot.rank {
        facts.push(rank.formatted_rank());
    }
    let mut details = row().gap(5.0).items_center();
    if let Some(flag) = region.as_deref().and_then(|r| s.flag(r)) {
        details = details.child(controls::flag(flag));
    }
    if !facts.is_empty() {
        details = details.child(text(facts.join(" · ")).font(SMALL).color(t.text_dim).wrap());
    }
    col()
        .key("add/found")
        .label(format!("{name}, {}", facts.join(", ")))
        .w_full()
        .gap(3.0)
        .child(text(name).font(NAME).color(t.text).truncate())
        .child(details)
}

fn ask_text(ask: &Ask) -> (&'static str, &'static str) {
    match ask {
        Ask::CloseMatch => (
            "A League match is running. Opening a new sign-in closes the game, which counts as leaving the match.",
            "Close game and continue",
        ),
        Ask::ReplaceUnsaved { .. } => (
            "The account signed in now isn't saved and would be lost. Save it first, or continue without saving it.",
            "Continue without saving",
        ),
        Ask::Restart => ("Riot Client restarts to open a new sign-in.", "Restart"),
    }
}

/// The add panel. Below `narrow` the primary action takes its own row.
pub fn add_panel(s: &State, t: &Theme, narrow: bool) -> El {
    let f = &s.add;
    let detection = s.detection();
    let ready = matches!(detection, Detection::Ready(_));
    let mut panel = col()
        .key("add-form")
        .role("region")
        .label("Add account")
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(t.surface)
        .border(1.0, t.accent)
        .child(text("Add account").role("heading").font(NAME).color(t.text));
    if !ready {
        let step = |n: &str, body: &str| {
            row()
                .w_full()
                .gap(10.0)
                .child(text(n).font(LABEL).color(t.text_dim).w(14.0).a11y_hidden())
                .child(text(body).font(BODY).color(t.text).wrap().grow(1.0).shrink())
        };
        panel = panel.child(
            col()
                .key("add/steps")
                .role("list")
                .w_full()
                .gap(6.0)
                .child(step("1", "Sign in to Riot Client with \"Stay signed in\" checked. 2FA works as usual."))
                .child(step("2", "The account shows up below on its own. Save it to switch to it in one click.")),
        );
    }

    let mut found = col().w_full().gap(8.0).padding(12.0).radius(10.0).fill(t.surface_selected);
    if let Detection::Ready(c) = &detection {
        found = found.child(found_card(c, s, t));
    }
    found = found.child(
        text(status(&detection, s))
            .key("add/status")
            .font(CAPTION)
            .color(t.text_dim)
            .wrap()
            .live_region(LiveRegion::Polite),
    );
    panel = panel.child(found);

    if ready {
        let alias = controls::field(text_input(&f.alias, BODY), t)
            .key("add/alias")
            .label("Nickname (optional)")
            .placeholder("Shown instead of the Riot ID", t.text_dim)
            .w_full()
            .on_edit(|s: &mut State| &mut s.add.alias)
            .on_input_change(|s: &mut State, _| s.add.error = None)
            .on_submit(|s: &mut State, _| s.save_detected());
        panel = panel.child(
            col()
                .w_full()
                .gap(6.0)
                .child(text("Nickname (optional)").font(LABEL).color(t.text).a11y_hidden())
                .child(alias),
        );
    }

    let mut problems: Vec<String> = f.error.iter().cloned().collect();
    if let Opening::Failed(e) = &f.opening {
        problems.push(e.clone());
    }
    for e in problems {
        panel = panel.child(
            text(e)
                .key("add/error")
                .role("alert")
                .font(CAPTION)
                .color(t.error)
                .wrap()
                .live_region(LiveRegion::Assertive),
        );
    }

    let save_label = match &detection {
        _ if f.saving => "Saving…",
        Detection::Ready(c) if c.existing.is_some() => "Update account",
        _ => "Save account",
    };
    let save = ready.then(|| {
        let enabled = !f.busy();
        let b = button("add/save", save_label, Tone::Primary, enabled, t);
        let b = if enabled { b.on_press(|s: &mut State, _: &mut Tx| s.save_detected()) } else { b };
        if narrow { b.w_full() } else { b }
    });
    let secondary = if ready || f.opening == Opening::Opened { Tone::Secondary } else { Tone::Primary };
    let mut actions = row().gap(8.0).flex_wrap().items_center();
    let mut save_row = None;
    match save {
        Some(save) if narrow => save_row = Some(save),
        Some(save) => actions = actions.child(save),
        None => {}
    }

    if let Opening::Ask(ask) = &f.opening {
        let (body, agree) = ask_text(ask);
        panel =
            panel.child(text(body).key("add/ask").font(CAPTION).color(t.text).wrap().live_region(LiveRegion::Polite));
        actions = actions
            .child(button("add/agree", agree, secondary, true, t).on_press(State::agree_clean_sign_in))
            .child(button("add/keep", "Back", Tone::Secondary, true, t).on_press(State::keep_current_sign_in));
    } else {
        if f.opening == Opening::Working {
            panel = panel.child(
                text("Saving the current sign-in, closing Riot and League and opening Riot Client on its sign-in screen.")
                    .key("add/working")
                    .font(CAPTION)
                    .color(t.text_dim)
                    .wrap()
                    .live_region(LiveRegion::Polite),
            );
        }
        let can_open = !f.busy() && !s.switcher.is_working() && detection != Detection::Unavailable;
        let other = button("add/sign-in", "Sign in to another account", secondary, can_open, t);
        actions = actions
            .child(if can_open { other.on_press(State::open_clean_sign_in) } else { other })
            .child(button("add/cancel", "Cancel", Tone::Secondary, !f.busy(), t).on_press(State::cancel_add));
    }
    let actions = match save_row {
        Some(save) => col().w_full().gap(8.0).child(save).child(actions),
        None => actions,
    };
    panel.child(actions).child(
        text("No password is stored; the sign-in is encrypted on this PC. Don't sign out in Riot Client later, or the saved sign-in stops working.")
            .font(CAPTION)
            .color(t.text_dim)
            .wrap(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::riot::live::Login;
    use switcher_core::AccountId;

    const A: &str = "aaaaaaaa-0000-0000-0000-000000000001";
    const B: &str = "bbbbbbbb-0000-0000-0000-000000000002";

    fn seen(file: Option<&str>, riot: Option<&str>, league: Option<&str>) -> Seen {
        let snapshot = league.or(riot).map(|p| Snapshot {
            puuid: p.into(),
            game_name: "Paper Crane".into(),
            tag_line: "ORI".into(),
            ..Snapshot::default()
        });
        Seen {
            live: Live { snapshot, riot_client: riot.map(|p| Login { signed_in: true, puuid: Some(p.into()) }) },
            file: SessionInfo { has_session: file.is_some(), puuid: file.map(Into::into), region: None },
        }
    }

    fn saved(puuid: &str) -> Vec<Account> {
        let draft = profile::Draft { riot_id: "Quiet Ember#MID".into(), region: "EUW".into(), alias: String::new() };
        let mut a = profile::validate(&draft, &[]).unwrap().into_account(AccountId("q".into()), 0);
        a.puuid = Some(puuid.into());
        vec![a]
    }

    #[test]
    fn only_a_file_that_names_its_owner_can_be_saved() {
        let unnamed =
            Seen { file: SessionInfo { has_session: true, puuid: None, region: None }, ..seen(None, Some(A), None) };
        assert_eq!(detect(&unnamed, &[]), Detection::Unnamed, "the live account may not be the file's");
        assert!(matches!(detect(&seen(Some(A), Some(A), None), &[]), Detection::Ready(c) if c.puuid == A));
    }

    #[test]
    fn a_client_signed_in_as_someone_else_is_never_mistaken_for_the_file() {
        assert_eq!(detect(&seen(Some(A), Some(B), None), &saved(A)), Detection::NotSaved, "no Update for A");
        assert_eq!(detect(&seen(Some(A), None, Some(B)), &[]), Detection::Unnamed, "League's account isn't the file's");
        assert!(
            matches!(detect(&seen(Some(A), None, None), &saved(A)), Detection::Ready(c) if c.existing.is_some()),
            "a file a saved profile owns updates it with no client open"
        );
        assert_eq!(detect(&seen(None, Some(A), None), &[]), Detection::NotSaved);
        assert_eq!(detect(&seen(None, None, None), &[]), Detection::Nothing);
    }
}
