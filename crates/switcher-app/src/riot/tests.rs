//! Switching, one test per case, against a fake host on a virtual clock.

use std::sync::{Arc, Mutex};

use proptest::prelude::*;

use super::fake::{Host, World};
use super::*;
use crate::riot::launcher::fake::Fake;

const OUTGOING: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const TARGET: &str = "bbbbbbbb-0000-0000-0000-000000000002";
const STRANGER: &str = "cccccccc-0000-0000-0000-000000000003";

fn session(puuid: &str, token: &str) -> Vec<u8> {
    format!(
        "riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: \"ssid\"\n                value: \"{token}\"\n            -   name: \"sub\"\n                value: \"{puuid}\"\n"
    )
    .into_bytes()
}

fn s(puuid: &str) -> Vec<u8> {
    session(puuid, "token")
}

fn no_sub(token: &str) -> Vec<u8> {
    format!("riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: \"ssid\"\n                value: \"{token}\"\n").into_bytes()
}

const SIGNED_OUT: &[u8] = b"riot-login:\n    persist: null";

fn id(s: &str) -> AccountId {
    AccountId(s.into())
}

fn account(name: &str, puuid: Option<&str>) -> Account {
    let mut a = switcher_core::profile::Validated {
        game_name: if name == "target" { "Target".into() } else { name.into() },
        tag_line: "EUW".into(),
        region: "EUW".into(),
        alias: None,
    }
    .into_account(id(name), 0);
    a.puuid = puuid.map(Into::into);
    a
}

struct T {
    host: Arc<Host>,
    launcher: Fake,
    store: Arc<SessionStore>,
    accounts: Vec<Account>,
    timing: Timing,
    progress: Mutex<Vec<String>>,
}

impl T {
    fn new() -> T {
        T {
            host: Arc::new(Host::default()),
            launcher: Fake::installed(),
            store: Arc::new(SessionStore::memory()),
            accounts: vec![account("target", None)],
            timing: Timing { timeout: Duration::from_secs(5), close_grace: Duration::from_millis(150) },
            progress: Mutex::default(),
        }
    }

    fn w(&self) -> std::sync::MutexGuard<'_, World> {
        self.host.w()
    }

    fn live(&self, bytes: &[u8]) {
        self.w().file = Some(bytes.to_vec());
    }

    fn run(&self, name: &str) {
        self.w().running.insert(name.into());
    }

    fn save(&self, who: &str, bytes: &[u8]) {
        self.store.save(&id(who), &Secret::new(bytes.to_vec())).unwrap();
    }

    fn saved(&self, who: &str) -> Option<Vec<u8>> {
        self.store.load(&id(who)).unwrap().map(|s| s.bytes().to_vec())
    }

    fn file(&self) -> Option<Vec<u8>> {
        self.w().file.clone()
    }

    fn riot(&self) -> Riot<'_> {
        let progress = |m: &str| self.progress.lock().unwrap().push(m.into());
        let progress: &dyn Fn(&str) = Box::leak(Box::new(progress));
        Riot {
            host: &*self.host,
            launcher: &self.launcher,
            store: &self.store,
            accounts: &self.accounts,
            timing: self.timing,
            progress,
        }
    }

    fn target(&self) -> &Account {
        self.accounts.iter().find(|a| a.id.0 == "target").unwrap()
    }

    fn switch_with(&self, current: Option<&str>, launch: LaunchTarget, consent: Consent) -> Result<Switched, Stop> {
        self.riot().switch(self.target(), current.map(id).as_ref(), launch, None, &consent)
    }

    fn switch(&self, current: Option<&str>, consent: Consent) -> Result<Switched, Stop> {
        self.switch_with(current, LaunchTarget::League, consent)
    }

    fn fresh(&self, current: Option<&str>) -> Result<(), Stop> {
        self.riot().fresh_sign_in(current.map(id).as_ref(), None, &Consent::default())
    }

    fn starts(&self) -> Vec<(PathBuf, LaunchTarget)> {
        self.launcher.starts.lock().unwrap().clone()
    }
}

fn discard(puuid: Option<&str>) -> Consent {
    Consent { discard: Some(puuid.map(Into::into)), ..Consent::default() }
}

fn ask_unsaved(puuid: Option<&str>) -> Stop {
    Stop::Ask(Ask::ReplaceUnsaved { puuid: puuid.map(Into::into) })
}

#[test]
fn the_real_host_uses_riots_own_file() {
    let file = System::new().file;
    assert!(file.ends_with(r"Riot Games\Riot Client\Data\RiotGamesPrivateSettings.yaml"), "{file:?}");
    assert!(file.starts_with(std::env::var("LOCALAPPDATA").unwrap()));
}

#[test]
fn a_readable_sign_in_left_by_a_killed_app_is_cleared() {
    let dir = crate::data::sessions::tests::scratch("riot-unfinished");
    std::fs::create_dir_all(&dir).unwrap();
    let host = System { file: dir.join("RiotGamesPrivateSettings.yaml"), ..System::new() };
    let old = format!("RiotGamesPrivateSettings.yaml.{}.tmp", "0a".repeat(16));
    let leave = || {
        for name in ["RiotGamesPrivateSettings.tmp-12-0", &old, "RiotClientSettings.tmp-12-0"] {
            std::fs::write(dir.join(name), "left").unwrap();
        }
    };
    let names = || {
        let mut names: Vec<_> =
            std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    };
    leave();
    super::Host::write(&host, b"new").unwrap();
    assert_eq!(names(), ["RiotClientSettings.tmp-12-0", "RiotGamesPrivateSettings.yaml"], "Riot's own files stay");
    leave();
    super::Host::clear(&host).unwrap();
    assert_eq!(names(), ["RiotClientSettings.tmp-12-0"]);
}

#[test]
fn tasklist_rows_name_programs_without_exe() {
    let csv = "\"System Idle Process\",\"0\",\"Services\",\"0\",\"8 K\"\r\n\"Riot Client.exe\",\"10\",\"Console\",\"1\",\"9 K\"\r\n\"LEAGUE OF LEGENDS.EXE\",\"1\"\n";
    assert_eq!(parse_tasklist(csv), ["System Idle Process", "Riot Client", "LEAGUE OF LEGENDS"]);
    assert!(parse_tasklist("INFO: No tasks are running.\n").is_empty());
}

#[test]
fn missing_snapshot_fails_before_anything_is_touched() {
    let t = T::new();
    t.live(&s(OUTGOING));
    t.run("RiotClientServices");
    assert_eq!(t.switch(Some("outgoing"), Consent::default()), Err(Stop::NoSignIn));
    assert!(t.w().calls.is_empty());
    assert_eq!(t.file(), Some(s(OUTGOING)));
    assert!(!t.store.has(&id("outgoing")));
}

#[test]
fn corrupt_snapshot_fails_before_closing_clients() {
    let dir = crate::data::sessions::tests::scratch("riot-corrupt");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("target.bin"), b"garbage").unwrap();
    let t = T { store: Arc::new(SessionStore::at(&dir)), ..T::new() };
    t.run("RiotClientServices");
    assert!(matches!(t.switch(None, Consent::default()), Err(Stop::Failed(_))));
    assert!(t.w().calls.is_empty());
}

#[test]
fn missing_client_fails_before_closing_clients() {
    let t = T { launcher: Fake { client: None, ..Fake::installed() }, ..T::new() };
    t.save("target", &s(TARGET));
    t.run("RiotClientServices");
    assert_eq!(t.switch(None, Consent::default()), Err(Stop::Failed(launcher::NOT_FOUND.into())));
    assert_eq!(t.fresh(None), Err(Stop::Failed(launcher::NOT_FOUND.into())));
    assert!(t.w().calls.is_empty());
}

#[test]
fn switch_restores_the_session_and_launches_league() {
    let t = T::new();
    t.save("target", &s(TARGET));
    let written = Secret::new(s(TARGET)).fingerprint();
    assert_eq!(t.switch(None, Consent::default()), Ok(Switched { puuid: Some(TARGET.into()), written }));
    assert_eq!(t.file(), Some(s(TARGET)));
    assert_eq!(t.starts(), [(t.launcher.client.clone().unwrap(), LaunchTarget::League)]);
}

#[test]
fn riot_client_only_launch_passes_its_target() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.switch_with(None, LaunchTarget::RiotClient, Consent::default()).unwrap();
    assert_eq!(t.starts()[0].1, LaunchTarget::RiotClient);
    assert!(launcher::arguments(LaunchTarget::RiotClient).is_empty());
}

#[test]
fn outgoing_session_is_saved_before_clients_are_closed() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.save("outgoing", &session(OUTGOING, "old"));
    t.live(&session(OUTGOING, "rotated"));
    t.run("RiotClientServices");
    let seen: Arc<Mutex<Option<Vec<u8>>>> = Arc::default();
    let (store, seen2) = (t.store.clone(), seen.clone());
    t.host.on_close(move |_| {
        let mut s = seen2.lock().unwrap();
        if s.is_none() {
            *s = store.load(&id("outgoing")).unwrap().map(|x| x.bytes().to_vec());
        }
    });
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    assert_eq!(*seen.lock().unwrap(), Some(session(OUTGOING, "rotated")));
    assert_eq!(t.file(), Some(s(TARGET)));
}

#[test]
fn tokens_written_during_shutdown_are_saved() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(OUTGOING)));
    t.save("target", &s(TARGET));
    t.live(&session(OUTGOING, "before"));
    t.run("RiotClientServices");
    t.host.on_kill(|w| w.file = Some(session(OUTGOING, "after")));
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    assert_eq!(t.saved("outgoing"), Some(session(OUTGOING, "after")));
}

#[test]
fn sign_out_during_shutdown_does_not_replace_the_backup() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(OUTGOING)));
    t.save("target", &s(TARGET));
    t.live(&s(OUTGOING));
    t.run("RiotClientServices");
    t.host.on_kill(|w| w.file = Some(SIGNED_OUT.to_vec()));
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    assert_eq!(t.saved("outgoing"), Some(s(OUTGOING)));
}

#[test]
fn signed_out_file_does_not_replace_a_good_snapshot() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.save("outgoing", &s(OUTGOING));
    t.live(b"rso-authenticator:\n    tdid:\n        value: device");
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    assert_eq!(t.saved("outgoing"), Some(s(OUTGOING)));
}

#[test]
fn another_accounts_session_does_not_replace_a_snapshot() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.save("outgoing", &s(OUTGOING));
    t.live(&s(STRANGER));
    t.switch(Some("outgoing"), discard(Some(STRANGER))).unwrap();
    assert_eq!(t.saved("outgoing"), Some(s(OUTGOING)));
}

#[test]
fn another_accounts_session_is_not_saved_against_a_known_puuid() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(OUTGOING)));
    t.save("target", &s(TARGET));
    t.live(&s(STRANGER));
    t.switch(Some("outgoing"), discard(Some(STRANGER))).unwrap();
    assert!(!t.store.has(&id("outgoing")));
}

#[test]
fn unknown_puuid_session_does_not_overwrite_account_with_known_puuid() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.save("outgoing", &s(OUTGOING));
    t.live(&no_sub("no-sub-token"));
    t.switch(Some("outgoing"), discard(None)).unwrap();
    assert_eq!(t.saved("outgoing"), Some(s(OUTGOING)));
}

#[test]
fn unsaved_live_session_aborts_switch_and_fresh_login_without_consent() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.save("outgoing", &s(OUTGOING));
    t.live(&s(STRANGER));
    t.run("RiotClientServices");
    assert_eq!(t.switch(None, Consent::default()), Err(ask_unsaved(Some(STRANGER))));
    assert_eq!(t.switch(Some("outgoing"), Consent::default()), Err(ask_unsaved(Some(STRANGER))));
    assert_eq!(t.fresh(None), Err(ask_unsaved(Some(STRANGER))));
    assert_eq!(t.fresh(Some("outgoing")), Err(ask_unsaved(Some(STRANGER))));
    assert!(t.w().calls.is_empty());
    assert_eq!(t.file(), Some(s(STRANGER)));
}

#[test]
fn running_match_aborts_switch_and_fresh_login_without_consent() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.run(GAME);
    assert_eq!(t.switch(None, Consent::default()), Err(Stop::Ask(Ask::CloseMatch)));
    assert_eq!(t.fresh(None), Err(Stop::Ask(Ask::CloseMatch)));
    assert!(t.w().calls.is_empty());
}

#[test]
fn a_sign_in_is_never_filed_under_a_profile_that_may_not_own_it() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(&"x".repeat(78))));
    t.save("target", &s(TARGET));
    t.live(&s(OUTGOING));
    let ask = Err(ask_unsaved(Some(OUTGOING)));
    assert_eq!(t.switch(Some("outgoing"), Consent::default()), ask, "a malformed PUUID proves nothing");
    t.accounts.last_mut().unwrap().puuid = None;
    assert_eq!(t.switch(Some("outgoing"), Consent::default()), ask);
    assert!(!t.store.has(&id("outgoing")));
    assert!(t.w().calls.is_empty(), "nothing was closed");
}

#[test]
fn a_saved_sign_in_that_is_another_accounts_is_not_restored() {
    let mut t = T::new();
    t.accounts = vec![account("target", Some(TARGET))];
    t.save("target", &s(STRANGER));
    assert!(matches!(t.switch(None, Consent::default()), Err(Stop::Failed(e)) if e.contains("another account")));
    assert!(t.w().calls.is_empty() && t.starts().is_empty());
}

#[test]
fn target_snapshot_is_not_overwritten_when_it_is_already_active() {
    for current in ["target", "TARGET"] {
        let t = T::new();
        t.save("target", &s(TARGET));
        t.live(&s(OUTGOING));
        t.switch(Some(current), discard(Some(OUTGOING))).unwrap();
        assert_eq!(t.saved("target"), Some(s(TARGET)), "{current}");
        assert_eq!(t.file(), Some(s(TARGET)), "{current}");
    }
}

#[test]
fn newer_live_tokens_of_the_target_are_not_rolled_back_and_refresh_its_backup() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.live(&session(TARGET, "rotated"));
    t.switch(Some("target"), Consent::default()).unwrap();
    assert_eq!(t.file(), Some(session(TARGET, "rotated")));
    assert_eq!(t.saved("target"), Some(session(TARGET, "rotated")));
}

#[test]
fn only_riot_and_league_processes_are_closed() {
    let t = T::new();
    t.save("target", &s(TARGET));
    let ours: std::collections::BTreeSet<String> = PROCESSES.iter().map(|p| (*p).to_owned()).collect();
    let others = ["vgc", "vgtray", "VALORANT-Win64-Shipping", "explorer"];
    for p in ours.iter().map(String::as_str).chain(others) {
        t.run(p);
    }
    t.switch(None, Consent { close_match: true, ..Consent::default() }).unwrap();
    let w = t.w();
    assert_eq!(w.killed, ours);
    assert_eq!(w.close_requested, ours);
    assert_eq!(w.running, others.iter().map(|o| (*o).to_owned()).collect());
}

#[test]
fn windows_that_close_gracefully_are_not_killed() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.run("LeagueClientUx");
    t.w().exits_on_close = true;
    t.switch(None, Consent::default()).unwrap();
    assert!(t.w().killed.is_empty());
}

#[test]
fn process_that_will_not_exit_aborts_before_the_swap() {
    let t = T { timing: Timing { timeout: Duration::from_millis(200), ..T::new().timing }, ..T::new() };
    t.save("target", &s(TARGET));
    t.live(&s(OUTGOING));
    t.run("RiotClientServices");
    t.w().ignores_kill = true;
    let r = t.switch(None, discard(Some(OUTGOING)));
    assert!(matches!(&r, Err(Stop::Failed(e)) if e.contains("did not close")), "{r:?}");
    assert_eq!(t.file(), Some(s(OUTGOING)));
    assert!(t.starts().is_empty());
}

#[test]
fn switch_waits_for_the_file_lock_to_release() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.live(&s(OUTGOING));
    t.w().locked_until = Duration::from_millis(250);
    t.switch(None, discard(Some(OUTGOING))).unwrap();
    assert!(t.w().now >= Duration::from_millis(250));
    assert_eq!(t.file(), Some(s(TARGET)));
}

#[test]
fn permanent_file_lock_times_out_without_launching() {
    let t = T { timing: Timing { timeout: Duration::from_millis(200), ..T::new().timing }, ..T::new() };
    t.save("target", &s(TARGET));
    t.live(&s(OUTGOING));
    t.w().locked_until = Duration::MAX;
    assert_eq!(t.switch(None, discard(Some(OUTGOING))), Err(Stop::Failed(LOCKED.into())));
    assert!(t.starts().is_empty());
}

#[test]
fn locked_session_file_is_an_error_instead_of_signed_out() {
    let t = T { timing: Timing { timeout: Duration::from_millis(150), ..T::new().timing }, ..T::new() };
    t.live(&s(OUTGOING));
    t.w().locked_until = Duration::MAX;
    assert_eq!(t.riot().capture().map(|_| ()), Err(LOCKED.into()));
}

#[test]
fn capture_returns_bytes_and_parsed_identity_together() {
    let t = T::new();
    t.live(&s(OUTGOING));
    let (bytes, info) = t.riot().capture().unwrap();
    assert_eq!(bytes.bytes(), s(OUTGOING));
    assert_eq!(info.puuid.as_deref(), Some(OUTGOING));
}

#[test]
fn discard_consent_is_bound_to_the_confirmed_puuid() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.live(&s(STRANGER));
    assert_eq!(t.switch(None, discard(Some(OUTGOING))), Err(ask_unsaved(Some(STRANGER))));
    t.switch(None, discard(Some(STRANGER))).unwrap();
    assert_eq!(t.file(), Some(s(TARGET)));
}

#[test]
fn restart_on_active_target_works_when_saved_snapshot_lacks_sub_cookie() {
    let mut t = T::new();
    t.accounts = vec![account("target", Some(TARGET))];
    t.save("target", &no_sub("old-token"));
    t.live(&session(TARGET, "fresh-token"));
    t.switch(Some("target"), Consent::default()).unwrap();
    assert_eq!(t.file(), Some(session(TARGET, "fresh-token")));
    assert_eq!(t.saved("target"), Some(session(TARGET, "fresh-token")));
}

#[test]
fn restart_restores_pre_close_rotated_target_tokens_if_shutdown_clears_session() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.live(&session(TARGET, "rotated-before-close"));
    t.run("RiotClientServices");
    t.host.on_kill(|w| w.file = Some(SIGNED_OUT.to_vec()));
    assert_eq!(t.switch(Some("target"), Consent::default()), Err(Stop::Ask(Ask::Restart)));
    assert!(t.w().calls.is_empty(), "asking restarts nothing");
    t.switch(Some("target"), Consent { restart: true, ..Consent::default() }).unwrap();
    assert_eq!(t.file(), Some(session(TARGET, "rotated-before-close")));
    assert_eq!(t.saved("target"), Some(session(TARGET, "rotated-before-close")));
}

#[test]
fn match_starting_during_close_grace_period_aborts_before_killing() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.run("RiotClientServices");
    t.host.on_close(|w| {
        w.running.insert(GAME.into());
    });
    assert_eq!(t.switch(None, Consent::default()), Err(Stop::Ask(Ask::CloseMatch)));
    assert!(!t.w().killed.contains(GAME));
    assert!(t.starts().is_empty());
}

#[test]
fn puuid_owner_is_backed_up_before_falling_back_to_unidentified_outgoing_account() {
    let mut t = T::new();
    t.accounts.push(account("real-owner", Some(STRANGER)));
    t.save("target", &s(TARGET));
    t.save("outgoing", &no_sub("outgoing-token"));
    t.live(&session(STRANGER, "real-owner-fresh"));
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    assert_eq!(t.saved("outgoing"), Some(no_sub("outgoing-token")));
    assert_eq!(t.saved("real-owner"), Some(session(STRANGER, "real-owner-fresh")));
}

#[test]
fn switch_reports_progress() {
    let t = T::new();
    t.save("target", &s(TARGET));
    t.switch(None, Consent::default()).unwrap();
    let p = t.progress.lock().unwrap();
    assert_eq!(p.last().map(String::as_str), Some("Switched to Target#EUW."));
    assert!(p.len() >= 4, "{p:?}");
}

#[test]
fn fresh_login_backs_up_clears_and_launches_league() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(OUTGOING)));
    t.live(&s(OUTGOING));
    t.w().bak = true;
    t.run("RiotClientServices");
    t.fresh(Some("outgoing")).unwrap();
    assert_eq!(t.saved("outgoing"), Some(s(OUTGOING)));
    assert_eq!((t.file(), t.w().bak), (None, false));
    assert!(t.w().killed.contains("RiotClientServices"));
    assert_eq!(t.starts()[0].1, LaunchTarget::League);
}

#[test]
fn fresh_login_works_without_any_riot_data() {
    let t = T::new();
    t.fresh(None).unwrap();
    assert_eq!(t.starts().len(), 1);
}

#[test]
fn no_active_session_is_reported_safely() {
    let t = T::new();
    assert!(t.riot().capture().is_err());
    t.live(SIGNED_OUT);
    assert!(t.riot().capture().is_err());
}

#[test]
fn progress_never_carries_a_token() {
    let mut t = T::new();
    t.accounts.push(account("outgoing", Some(OUTGOING)));
    t.save("target", &session(TARGET, "SECRET-TARGET"));
    t.live(&session(OUTGOING, "SECRET-OUT"));
    t.run("RiotClientServices");
    t.switch(Some("outgoing"), Consent::default()).unwrap();
    let all = t.progress.lock().unwrap().join("\n");
    assert!(!all.contains("SECRET"), "{all}");
}

// Randomized: any mix of saved sign-ins, live file, what Riot writes while closing, consent and
// file locks. Whatever happens, a saved sign-in is only ever replaced by a signed-in file of the
// same account, and Riot Client starts exactly when the switch succeeds.

#[derive(Clone, Debug)]
enum File {
    None,
    SignedOut,
    Of(usize, u8),
    NoSub(u8),
}

const PUUIDS: [&str; 4] = [OUTGOING, TARGET, STRANGER, "dddddddd-0000-0000-0000-000000000004"];

fn bytes(f: &File) -> Option<Vec<u8>> {
    match f {
        File::None => None,
        File::SignedOut => Some(SIGNED_OUT.to_vec()),
        File::Of(i, v) => Some(session(PUUIDS[*i], &format!("t{v}"))),
        File::NoSub(v) => Some(no_sub(&format!("n{v}"))),
    }
}

fn file() -> impl Strategy<Value = File> {
    prop_oneof![
        Just(File::None),
        Just(File::SignedOut),
        (0..4usize, 0..3u8).prop_map(|(i, v)| File::Of(i, v)),
        (0..2u8).prop_map(File::NoSub),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]
    #[test]
    fn a_saved_sign_in_is_never_replaced_by_someone_elses(
        saved in proptest::collection::vec(proptest::option::of(file()), 3),
        recorded in proptest::collection::vec(proptest::option::of(0..4usize), 3),
        live in file(),
        on_close in proptest::option::of(file()),
        on_kill in proptest::option::of(file()),
        running in any::<bool>(),
        game in any::<bool>(),
        exits in any::<bool>(),
        current in proptest::option::of(0..3usize),
        close_match in any::<bool>(),
        restart in any::<bool>(),
        discard_any in proptest::option::of(proptest::option::of(0..4usize)),
        lock_ms in prop_oneof![Just(0u64), Just(300), Just(u64::MAX)],
    ) {
        let names = ["target", "other", "third"];
        let mut t = T::new();
        t.accounts = names.iter().zip(&recorded).map(|(n, r)| account(n, r.map(|i| PUUIDS[i]))).collect();
        for (n, f) in names.iter().zip(&saved) {
            if let Some(b) = f.as_ref().and_then(bytes) {
                t.save(n, &b);
            }
        }
        {
            let mut w = t.w();
            w.file = bytes(&live);
            if running { w.running.insert("RiotClientServices".into()); }
            if game { w.running.insert(GAME.into()); }
            w.exits_on_close = exits;
            w.locked_until = Duration::from_millis(lock_ms);
        }
        if let Some(f) = on_close { t.host.on_close(move |w| w.file = bytes(&f)); }
        if let Some(f) = on_kill { t.host.on_kill(move |w| w.file = bytes(&f)); }
        let before: Vec<Option<Vec<u8>>> = names.iter().map(|n| t.saved(n)).collect();
        let expected: Vec<Option<String>> = names.iter().map(|n| t.riot().expected(&id(n))).collect();
        let consent = Consent {
            close_match,
            restart,
            discard: discard_any.map(|d| d.map(|i| PUUIDS[i].to_owned())),
        };

        let result = t.switch(current.map(|i| names[i]), consent);

        for (i, n) in names.iter().enumerate() {
            let after = t.saved(n);
            if after != before[i] {
                let info = Secret::new(after.clone().unwrap()).info();
                prop_assert!(info.has_session, "{n} got a signed-out file");
                if let Some(e) = &expected[i] {
                    prop_assert_eq!(info.puuid.as_deref(), Some(e.as_str()), "{} got another account's sign-in", n);
                }
            }
        }
        prop_assert_eq!(t.starts().len(), usize::from(result.is_ok()));
        if result.is_ok() {
            let live = Secret::new(t.file().unwrap()).info();
            prop_assert!(live.has_session);
            if let (Some(e), Some(p)) = (&expected[0], &live.puuid) {
                prop_assert_eq!(p, e, "restored someone else's sign-in");
            }
        }
        if game && !close_match {
            prop_assert!(!t.w().killed.contains(GAME));
        }
    }
}
