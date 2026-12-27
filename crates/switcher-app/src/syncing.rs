//! Keeps saved profiles' details current. While Riot Client or League Client runs, the signed-in
//! account syncs every few seconds. Refresh all also reaches signed-out accounts through the Riot
//! API when a key is saved, and fills accounts never synced here from the Windows app's last known
//! details. After a switch, it watches whether Riot Client accepts the restored sign-in, and asks
//! for a new sign-in when it doesn't.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use rune::credentials::Credentials;
use rune::rune_json::{self, Value};
use rune_update::transport::Transport;
use switcher_core::session::{Secret, SessionInfo};
use switcher_core::switch::{Begin, Mode, Outcome};
use switcher_core::sync::{self, QueueEntry, Snapshot};
use switcher_core::{Account, AccountId, Day};

use crate::data::apikey;
use crate::riot::live::{Live, Source};
use crate::riot::{self, api, icons};
use crate::switching::{ListNotice, unix};
use crate::{State, clock};

pub const EVERY: Duration = Duration::from_secs(8);
const WATCH_EVERY: Duration = Duration::from_secs(2);
/// How long after a switch Riot Client has to accept or turn down the restored sign-in.
const WATCH_FOR: i64 = 120;
/// How long Riot Client may sit signed out after a switch before the sign-in counts as turned down.
const SIGNED_OUT_FOR: i64 = 30;
/// A sync that changes nothing shown is saved at most this often.
const PERSIST_EVERY: i64 = 120;

/// Riot's sign-in file as a watch sees it: never its contents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileState {
    pub has_session: bool,
    pub fingerprint: u64,
    pub matches: bool,
}

#[derive(Debug, Default)]
pub struct Probe {
    pub live: Live,
    pub file: Option<FileState>,
    /// The switch being watched when the probe began. It says nothing about any other.
    pub watched: Option<(AccountId, u64, i64)>,
    /// For the add panel open at the time, by its generation: who the sign-in file belongs to, or
    /// `None` when it couldn't be read.
    pub sign_in: Option<(u32, Option<SessionInfo>)>,
}

/// A switch whose sign-in Riot Client hasn't yet accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Watch {
    pub id: AccountId,
    pub expected: Option<String>,
    pub written: u64,
    pub started: i64,
    signed_out_since: Option<i64>,
    file_rejects: u8,
}

impl Watch {
    fn key(&self) -> (AccountId, u64, i64) {
        (self.id.clone(), self.written, self.started)
    }

    pub fn new(id: AccountId, switched: &riot::Switched, now: i64) -> Watch {
        Watch {
            id,
            expected: switched.puuid.clone(),
            written: switched.written,
            started: now,
            signed_out_since: None,
            file_rejects: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Waiting,
    Accepted,
    Rejected,
    /// Riot Client is signed in to someone else, or never answered: stop watching quietly.
    GaveUp,
}

fn same(a: Option<&str>, b: Option<&str>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b))
}

/// What one probe says about the watched sign-in. Riot's file holding no sign-in on
/// two checks running, or staying signed out for `SIGNED_OUT_FOR`, means it turned the sign-in down.
pub fn judge(w: &mut Watch, probe: &Probe, now: i64) -> Verdict {
    if let Some(login) = &probe.live.riot_client
        && login.signed_in
    {
        return if w.expected.is_none() || same(login.puuid.as_deref(), w.expected.as_deref()) {
            Verdict::Accepted
        } else {
            Verdict::GaveUp
        };
    }
    if let Some(file) = probe.file.filter(|f| f.fingerprint != w.written) {
        if file.has_session && file.matches {
            return Verdict::Accepted;
        }
        w.file_rejects = if file.has_session { 0 } else { w.file_rejects + 1 };
        if w.file_rejects >= 2 {
            return Verdict::Rejected;
        }
    } else {
        w.file_rejects = 0;
    }
    match &probe.live.riot_client {
        Some(_) => {
            let since = *w.signed_out_since.get_or_insert(now);
            if now - since >= SIGNED_OUT_FOR {
                return Verdict::Rejected;
            }
        }
        None => w.signed_out_since = None,
    }
    if now - w.started > WATCH_FOR { Verdict::GaveUp } else { Verdict::Waiting }
}

/// The Windows app's last known details for one of its accounts: its id, PUUID and a snapshot.
pub fn windows_details(r: &Value, today: Day) -> Option<(AccountId, Option<String>, Snapshot)> {
    let s = |v: &Value, k: &str| {
        v.get(k).and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(str::to_owned)
    };
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_i64);
    let id = AccountId(s(r, "Id")?);
    let puuid = s(r, "Puuid").filter(|p| switcher_core::session::is_guid(p));
    let synced = s(r, "LastSyncedAt")?.parse::<jiff::Timestamp>().ok()?.as_second();
    let rank = r.get("RankedSolo").filter(|_| r.get("HasRankData").and_then(Value::as_bool) == Some(true)).map(|q| {
        let (tier, division) = (s(q, "Tier").unwrap_or_default(), s(q, "Division").unwrap_or_default());
        let int = |k: &str| n(q, k).and_then(|x| i32::try_from(x).ok()).unwrap_or(0);
        let mut rank = QueueEntry {
            tier: &tier,
            division: &division,
            league_points: int("LeaguePoints"),
            wins: int("Wins"),
            losses: int("Losses"),
            provisional: q.get("IsProvisional").and_then(Value::as_bool).unwrap_or(false),
            days_until_decay: None,
        }
        .into_rank(today);
        rank.estimated_decay = s(q, "EstimatedDecayDate")
            .and_then(|d| d.parse::<jiff::civil::Date>().ok())
            .map(|d| Day::from_ymd(i32::from(d.year()), d.month() as u32, d.day() as u32))
            .filter(|_| rank.max_decay_days() > 0);
        rank
    });
    let small = |k: &str| n(r, k).and_then(|x| u32::try_from(x).ok());
    let snapshot = Snapshot {
        puuid: puuid.clone().unwrap_or_default(),
        game_name: String::new(),
        tag_line: String::new(),
        level: small("SummonerLevel").filter(|l| *l > 0),
        icon: small("ProfileIconId"),
        region: None,
        rank,
        fetched_at: synced,
    };
    Some((id, puuid, snapshot))
}

fn windows_records(dir: &Path) -> Vec<Value> {
    std::fs::read_to_string(dir.join("accounts.json"))
        .ok()
        .and_then(|t| rune_json::parse_owned(&t).ok())
        .and_then(|mut v| match &mut v {
            Value::Array(items) => Some(std::mem::take(items)),
            _ => None,
        })
        .unwrap_or_default()
}

/// What Refresh all found, applied on the UI thread.
#[derive(Debug, Default)]
pub struct Refreshed {
    live: Option<Snapshot>,
    by_api: Vec<(AccountId, Snapshot)>,
    from_windows: Vec<(AccountId, Snapshot)>,
    had_key: bool,
    error: Option<String>,
}

pub struct RefreshInputs {
    pub accounts: Vec<Account>,
    pub live: Option<Arc<dyn Source>>,
    pub league_override: Option<String>,
    pub transport: Arc<dyn Transport>,
    pub credentials: Credentials,
    pub windows_app: Option<PathBuf>,
    pub today: Day,
    pub now: i64,
}

pub fn refresh(i: RefreshInputs) -> Refreshed {
    let mut out = Refreshed {
        live: i.live.as_ref().and_then(|s| s.fetch(i.league_override.as_deref(), i.today, i.now).snapshot),
        ..Refreshed::default()
    };
    let key = match apikey::read(&i.credentials) {
        Ok(Some(saved)) => String::from_utf8(saved.secret().to_vec()).ok().map(|k| k.trim().to_owned()),
        _ => None,
    }
    .filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_graphic()));
    if let Some(key) = &key {
        out.had_key = true;
        // The clients just gave the signed-in account's details, and they know more than the API.
        let live = out.live.as_ref().map(|l| l.puuid.clone());
        for a in i.accounts.iter().filter(|a| !same(a.puuid.as_deref(), live.as_deref())) {
            match api::refresh(&*i.transport, key, a, i.today, i.now) {
                Ok(Some(s)) => out.by_api.push((a.id.clone(), s)),
                Ok(None) => {}
                Err(e) => {
                    let stop = e == api::BAD_KEY || e == api::LIMITED;
                    out.error.get_or_insert(e);
                    if stop {
                        break;
                    }
                }
            }
        }
    }
    if let Some(dir) = &i.windows_app {
        out.from_windows = windows_snapshots(dir, &i.accounts, i.today);
    }
    out
}

/// The Windows app's last known details for the profiles it also has, matched by id or PUUID.
fn windows_snapshots(dir: &Path, accounts: &[Account], today: Day) -> Vec<(AccountId, Snapshot)> {
    windows_records(dir)
        .iter()
        .filter_map(|r| {
            let (id, puuid, snap) = windows_details(r, today)?;
            let mine = accounts
                .iter()
                .find(|a| a.id == id || (puuid.is_some() && same(a.puuid.as_deref(), puuid.as_deref())))?;
            Some((mine.id.clone(), snap))
        })
        .collect()
}

impl State {
    fn live_enabled(&self) -> bool {
        self.live.is_some()
            && !self.accounts_are_demo
            && ((self.prefs.values.auto_sync && !self.accounts.is_empty()) || self.watch.is_some() || self.add.open)
    }

    /// Starts the next probe when one is due, and wakes the window for the one after.
    pub fn schedule_probe(&mut self, now: SystemTime, tx: &mut rune::Tx) {
        if !self.live_enabled() {
            return;
        }
        let every = if self.watch.is_some() || self.add.open { WATCH_EVERY } else { EVERY };
        let due = self.next_probe.is_none_or(|at| now >= at);
        if due
            && !self.probe_job.is_busy()
            && !self.switcher.is_working()
            && !self.add_job.is_busy()
            && !self.save_job.is_busy()
        {
            self.next_probe = Some(now + every);
            self.request_probe(now);
        }
        if let Some(at) = self.next_probe {
            tx.wake_at_wall_time_key(crate::SYNC_WAKE, at.max(now + Duration::from_millis(250)));
        }
    }

    fn request_probe(&mut self, now: SystemTime) {
        let Some(source) = self.live.clone() else { return };
        let (today, _) = clock::local_day(now, &self.zone);
        let league = self.prefs.values.league_client_path.clone();
        let watch = self.watch.as_ref().map(|w| w.expected.clone());
        let watched = self.watch.as_ref().map(Watch::key);
        let adding = self.add.open.then_some(self.add.generation);
        let host = self.riot.clone();
        let at = unix(now);
        self.probe_job.request((), move |()| {
            let live = source.fetch(league.as_deref(), today, at);
            // The sign-in file is only looked at while a switch is watched or an account is added.
            if watch.is_none() && adding.is_none() {
                return Probe { live, ..Probe::default() };
            }
            let Ok(bytes) = host.read(false) else {
                return Probe { live, watched, file: None, sign_in: adding.map(|g| (g, None)) };
            };
            let secret = bytes.map(Secret::new);
            let info = secret.as_ref().map(Secret::info).unwrap_or_default();
            let file = watch.map(|expected| FileState {
                has_session: info.has_session,
                fingerprint: secret.as_ref().map_or(0, Secret::fingerprint),
                matches: secret.is_some() && (expected.is_none() || same(info.puuid.as_deref(), expected.as_deref())),
            });
            Probe { live, watched, file, sign_in: adding.map(|g| (g, Some(info))) }
        });
    }

    pub fn land_probe(&mut self, probe: Probe, now: SystemTime) -> bool {
        let at = unix(now);
        let mut changed = false;
        if let Some(snapshot) = &probe.live.snapshot {
            changed |= self.apply_live(snapshot, at);
        }
        if let Some((generation, file)) = probe.sign_in.clone() {
            changed |= self.land_seen(generation, &probe.live, file);
        }
        if let Some(mut w) = self.watch.take_if(|w| probe.watched == Some(w.key())) {
            match judge(&mut w, &probe, at) {
                Verdict::Waiting => self.watch = Some(w),
                Verdict::Accepted | Verdict::GaveUp => {}
                Verdict::Rejected => {
                    self.reject_sign_in(&w.id);
                    changed = true;
                }
            }
        }
        self.request_icons();
        changed
    }

    /// Applies the signed-in account's details to its profile. A change shown is saved at once;
    /// otherwise only the sync time moves, saved every couple of minutes.
    fn apply_live(&mut self, snapshot: &Snapshot, at: i64) -> bool {
        let mut next = self.accounts.clone();
        let Some(owner) = sync::owner(&mut next, snapshot) else { return false };
        let shown = sync::apply(owner, snapshot);
        if shown || at - self.last_sync_save >= PERSIST_EVERY {
            self.last_sync_save = at;
            if let Err(e) = self.commit(next) {
                self.notice = Some(ListNotice::Failed(e));
            }
        } else {
            self.accounts = next;
        }
        true
    }

    /// Riot Client turned the restored sign-in down. Marks the profile and opens a sign-in for it:
    /// Riot Client is already on its sign-in screen.
    fn reject_sign_in(&mut self, id: &AccountId) {
        let Some(name) = self.account(id).map(Account::riot_id) else { return };
        let mut next = self.accounts.clone();
        if let Some(a) = next.iter_mut().find(|a| &a.id == id) {
            a.sign_in_rejected = true;
        }
        if let Err(e) = self.commit(next) {
            self.notice = Some(ListNotice::Failed(e));
            return;
        }
        self.notice = Some(ListNotice::Failed(format!(
            "Riot Client didn't accept the saved sign-in for {name}. It may have expired or been signed out. Sign in to it again below to save a new one."
        )));
        if self.switcher.begin(id, Mode::SignIn) == Begin::Start {
            self.switch_error = None;
            self.switcher.settle(id, Outcome::SignIn);
        }
    }

    /// On launch, gives profiles never synced here the Windows app's last known details, so they
    /// aren't blank until each account is signed in once.
    pub fn fill_from_windows_app(&mut self, now: SystemTime) {
        let Some(dir) = &self.windows_app else { return };
        if self.accounts_are_demo || self.accounts.iter().all(|a| a.last_synced_at.is_some()) {
            return;
        }
        let (today, _) = clock::local_day(now, &self.zone);
        let mut next = self.accounts.clone();
        let mut filled = false;
        for (id, s) in windows_snapshots(dir, &next, today) {
            if let Some(a) = next.iter_mut().find(|a| a.id == id && a.last_synced_at.is_none()) {
                sync::apply(a, &s);
                filled = true;
            }
        }
        if filled && let Err(e) = self.commit(next) {
            self.notice = Some(ListNotice::Failed(e));
        }
    }

    pub fn refresh_all(&mut self, now: SystemTime) {
        if self.refresh_job.is_busy() || self.accounts_are_demo || self.accounts.is_empty() {
            return;
        }
        let (today, _) = clock::local_day(now, &self.zone);
        let inputs = RefreshInputs {
            accounts: self.accounts.clone(),
            live: self.live.clone(),
            league_override: self.prefs.values.league_client_path.clone(),
            transport: self.transport.clone(),
            credentials: self.credentials.clone(),
            windows_app: self.windows_app.clone(),
            today,
            now: unix(now),
        };
        // Icons that couldn't be had before get another try.
        self.icons_wanted.retain(|id| self.profile_icons.iter().any(|(i, _)| i == id));
        self.notice = None;
        self.refresh_job.request((), move |()| refresh(inputs));
    }

    pub fn land_refresh(&mut self, r: Refreshed, now: SystemTime) -> bool {
        let at = unix(now);
        let mut next = self.accounts.clone();
        let mut updated: Vec<AccountId> = Vec::new();
        let mut touch = |next: &mut Vec<Account>, id: &AccountId, s: &Snapshot, only_unsynced: bool| {
            if let Some(a) = next.iter_mut().find(|a| &a.id == id)
                && !(only_unsynced && a.last_synced_at.is_some())
            {
                // A sync that landed while this ran is newer.
                if a.last_synced_at.is_none_or(|at| at <= s.fetched_at) {
                    sync::apply(a, s);
                }
                if !updated.contains(id) {
                    updated.push(id.clone());
                }
            }
        };
        if let Some(live) = &r.live
            && let Some(owner) = sync::owner(&mut next, live).map(|a| a.id.clone())
        {
            touch(&mut next, &owner, live, false);
        }
        for (id, s) in &r.by_api {
            touch(&mut next, id, s, false);
        }
        for (id, s) in &r.from_windows {
            touch(&mut next, id, s, true);
        }
        let total = next.len();
        let n = updated.len();
        if n > 0 {
            self.last_sync_save = at;
            if let Err(e) = self.commit(next) {
                self.notice = Some(ListNotice::Failed(e));
                return true;
            }
        }
        let counted = if total == 1 { "the account".to_owned() } else { format!("{n} of {total} accounts") };
        self.notice = Some(match (&r.error, n) {
            (Some(e), _) => ListNotice::Failed(format!("{e} Updated {counted}.")),
            (None, 0) => ListNotice::Failed(
                "Nothing to update. Open Riot Client or League Client to sync the signed-in account, or save a Riot API key in Settings to refresh the others.".into(),
            ),
            (None, _) if r.had_key || n == total => ListNotice::Done(format!("Updated {counted}.")),
            (None, _) => ListNotice::Done(format!(
                "Updated {counted}. Save a Riot API key in Settings to refresh signed-out accounts too."
            )),
        });
        self.request_icons();
        true
    }

    /// Fetches the profile icons the list shows and doesn't have yet.
    pub fn request_icons(&mut self) {
        if self.icon_job.is_busy() || self.images.is_none() {
            return;
        }
        let mut ids: Vec<u32> = self.accounts.iter().filter_map(|a| a.profile_icon_id).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.retain(|id| !self.icons_wanted.contains(id));
        if ids.is_empty() {
            return;
        }
        self.icons_wanted.extend(ids.iter().copied());
        let (transport, dir) = (self.transport.clone(), self.data_dir.as_ref().map(|d| d.join(icons::DIR)));
        self.icon_job.request((), move |()| icons::load(&*transport, dir.as_deref(), &ids));
    }

    pub fn land_icons(&mut self, loaded: Vec<(u32, Vec<u8>)>) -> bool {
        let Some(cache) = &self.images else { return false };
        for (id, bytes) in loaded {
            if !self.profile_icons.iter().any(|(i, _)| *i == id) {
                self.profile_icons.push((id, cache.load(bytes)));
            }
        }
        // Icons that arrived after the request may still be missing.
        self.request_icons();
        true
    }

    pub fn profile_icon(&self, id: Option<u32>) -> Option<&rune::Image> {
        let id = id?;
        self.profile_icons.iter().find(|(i, _)| *i == id).map(|(_, image)| image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::riot::live::Login;

    const P: &str = "5f306839-d26c-5fbd-b1c9-a8a85e9b8101";
    const OTHER: &str = "adea700a-7944-51f9-8aa9-f22729043200";

    fn watch() -> Watch {
        Watch::new(AccountId("a".into()), &riot::Switched { puuid: Some(P.into()), written: 42 }, 1_000)
    }

    fn probe(login: Option<(bool, &str)>, file: Option<(bool, u64)>) -> Probe {
        Probe {
            live: Live {
                snapshot: None,
                riot_client: login.map(|(signed_in, p)| Login { signed_in, puuid: Some(p.into()) }),
            },
            file: file.map(|(has_session, fingerprint)| FileState { has_session, fingerprint, matches: has_session }),
            sign_in: None,
            watched: None,
        }
    }

    #[test]
    fn riot_client_signed_in_as_the_target_accepts() {
        assert_eq!(judge(&mut watch(), &probe(Some((true, &P.to_uppercase())), None), 1_005), Verdict::Accepted);
        assert_eq!(judge(&mut watch(), &probe(Some((true, OTHER)), None), 1_005), Verdict::GaveUp);
        assert_eq!(judge(&mut watch(), &probe(None, Some((true, 7))), 1_005), Verdict::Accepted, "a refreshed file");
    }

    #[test]
    fn an_untouched_file_or_a_quiet_client_keeps_waiting() {
        let mut w = watch();
        assert_eq!(judge(&mut w, &probe(None, Some((true, 42))), 1_002), Verdict::Waiting);
        assert_eq!(judge(&mut w, &probe(None, None), 1_050), Verdict::Waiting);
        assert_eq!(judge(&mut w, &probe(None, None), 1_000 + WATCH_FOR + 1), Verdict::GaveUp);
    }

    #[test]
    fn a_file_rewritten_without_a_sign_in_twice_running_rejects() {
        let mut w = watch();
        assert_eq!(
            judge(&mut w, &probe(None, Some((false, 9))), 1_002),
            Verdict::Waiting,
            "once may be a write in progress"
        );
        assert_eq!(judge(&mut w, &probe(None, Some((true, 42))), 1_004), Verdict::Waiting);
        assert_eq!(judge(&mut w, &probe(None, Some((false, 9))), 1_006), Verdict::Waiting, "the count restarts");
        assert_eq!(judge(&mut w, &probe(None, Some((false, 9))), 1_008), Verdict::Rejected);
    }

    #[test]
    fn riot_client_staying_signed_out_rejects() {
        let mut w = watch();
        assert_eq!(judge(&mut w, &probe(Some((false, P)), Some((true, 42))), 1_010), Verdict::Waiting);
        assert_eq!(judge(&mut w, &probe(Some((false, P)), Some((true, 42))), 1_030), Verdict::Waiting);
        assert_eq!(judge(&mut w, &probe(Some((false, P)), Some((true, 42))), 1_040), Verdict::Rejected);

        let mut w = watch();
        judge(&mut w, &probe(Some((false, P)), None), 1_010);
        judge(&mut w, &probe(None, None), 1_020);
        assert_eq!(
            judge(&mut w, &probe(Some((false, P)), None), 1_045),
            Verdict::Waiting,
            "a closed client restarts the clock"
        );
    }

    #[test]
    fn the_windows_apps_last_known_details_read() {
        let r = rune_json::parse_owned(&format!(
            r#"{{"Id":"5af10d9f97e34c639caf2c6462114249","Puuid":"{P}","GameName":"dizzy","SummonerLevel":43,"ProfileIconId":3494,
            "RankedSolo":{{"Tier":"DIAMOND","Division":"II","LeaguePoints":12,"Wins":5,"Losses":4,"EstimatedDecayDate":"2026-12-30","IsProvisional":false}},
            "HasRankData":true,"LastSyncedAt":"2026-12-16T16:02:35.4761723+00:00"}}"#
        ))
        .unwrap();
        let (id, puuid, s) = windows_details(&r, Day::from_ymd(2026, 12, 21)).unwrap();
        assert_eq!((id.0.as_str(), puuid.as_deref()), ("5af10d9f97e34c639caf2c6462114249", Some(P)));
        assert_eq!((s.level, s.icon, s.fetched_at), (Some(43), Some(3494), 1_797_436_955));
        let rank = s.rank.unwrap();
        assert_eq!(rank.formatted_rank(), "Diamond II 12 LP");
        assert_eq!(rank.estimated_decay, Some(Day::from_ymd(2026, 12, 30)));

        let unsynced = rune_json::parse_owned(r#"{"Id":"x","LastSyncedAt":null}"#).unwrap();
        assert!(windows_details(&unsynced, Day::from_ymd(2026, 12, 21)).is_none());
    }
}
