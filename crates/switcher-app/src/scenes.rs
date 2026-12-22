//! Fictional states for headless snapshots and tests. Nothing here is ever saved.

use super::*;

pub(crate) fn first_ranked(s: &State) -> AccountId {
    let first = list::apply(&s.accounts, &ListQuery { sort: SortOrder::Rank, ..ListQuery::default() })[0];
    s.accounts[first].id.clone()
}

/// A demo switch at a given step, without starting anything.
pub(crate) fn demo_switch(s: &mut State, outcome: Option<Outcome>) {
    let id = first_ranked(s);
    s.switcher.begin(&id, Mode::Restore);
    if let Some(outcome) = outcome {
        s.switcher.settle(&id, outcome);
    }
}

/// Three fictional saved profiles, as a person might have added them.
pub(crate) fn sample_profiles(s: &mut State) {
    let now = switching::unix(SystemTime::now());
    for (i, (riot_id, region, alias)) in
        [("Paper Crane#ORI", "EUW", "Main"), ("Quiet Ember#MID", "EUW", ""), ("Northwind#KR1", "KR", "")]
            .into_iter()
            .enumerate()
    {
        let draft = profile::Draft { riot_id: riot_id.into(), region: region.into(), alias: alias.into() };
        let mut a =
            profile::validate(&draft, &s.accounts).unwrap().into_account(AccountId(format!("p{i}")), now - 86_400 * 9);
        if i == 0 {
            a.last_switched_at = Some(now - 7_300);
            a.summoner_level = Some(187);
            a.last_synced_at = Some(now - 7_200);
            let today = clock::local_day(SystemTime::now(), &s.zone).0;
            let gold = switcher_core::sync::QueueEntry {
                tier: "GOLD",
                division: "II",
                league_points: 40,
                wins: 31,
                losses: 27,
                provisional: false,
                days_until_decay: None,
            };
            a.ranked_solo = gold.into_rank(today);
        }
        s.accounts.push(a);
    }
}

/// The README's screenshot: the fictional accounts as they look once each has a saved sign-in.
fn readme(s: &mut State) {
    s.load_demo();
    s.accounts_are_demo = false;
    s.prefs.values.colored_rank_text = true;
    for a in &mut s.accounts {
        a.last_synced_at = a.last_synced_at.or(a.last_switched_at);
        let sign_in = switcher_core::session::Secret::new(b"fictional".to_vec());
        s.sessions.save(&a.id, &sign_in).ok();
    }
}

/// The add panel over a fictional sign-in: found when `signed_in`, already saved when `known`.
pub(crate) fn add_scene(s: &mut State, name: &str, signed_in: bool, known: bool) {
    const PUUID: &str = "5f306839-d26c-5fbd-b1c9-a8a85e9b8101";
    if known && let Some(a) = s.accounts.iter_mut().find(|a| a.game_name == name) {
        a.puuid = Some(PUUID.into());
    }
    let snapshot = switcher_core::sync::Snapshot {
        puuid: PUUID.into(),
        game_name: name.into(),
        tag_line: if known { "MID" } else { "DUO" }.into(),
        level: Some(212),
        region: Some("EUW".into()),
        ..Default::default()
    };
    let seen = adding::Seen {
        live: live::Live {
            snapshot: signed_in.then_some(snapshot),
            riot_client: Some(live::Login { signed_in, puuid: signed_in.then(|| PUUID.into()) }),
        },
        file: switcher_core::session::SessionInfo {
            has_session: signed_in,
            puuid: signed_in.then(|| PUUID.into()),
            region: None,
        },
    };
    s.add = AddFlow { open: true, seen: Some(seen), ..AddFlow::default() };
}

struct WaitingClient;

impl live::Source for WaitingClient {
    fn fetch(&self, _: Option<&str>, _: Day, _: i64) -> live::Live {
        live::Live::default()
    }
}

pub(crate) type Scene = (&'static str, fn(&mut State));

pub(crate) const SCENES: &[Scene] = &[
    ("default", State::load_demo),
    ("readme", readme),
    ("empty", |_| {}),
    ("profiles", sample_profiles),
    ("add-unavailable", |s| s.add.open = true),
    ("add-looking", |s| {
        s.add.open = true;
        s.live = Some(Arc::new(WaitingClient));
    }),
    ("add-idle", |s| add_scene(s, "", false, false)),
    ("add-unnamed", |s| {
        add_scene(s, "", false, false);
        s.add.seen.as_mut().unwrap().file.has_session = true;
    }),
    ("add-unsaved", |s| {
        add_scene(s, "Velvet Hour", true, false);
        s.add.seen.as_mut().unwrap().file.has_session = false;
    }),
    ("add-working", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Working;
    }),
    ("add-failed", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Failed(launcher::NOT_FOUND.into());
    }),
    ("add-match", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Ask(switcher_core::Ask::CloseMatch);
    }),
    ("add-replace", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Ask(switcher_core::Ask::ReplaceUnsaved { puuid: None });
    }),
    ("add-restart", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Ask(switcher_core::Ask::Restart);
    }),
    ("add-saving", |s| {
        add_scene(s, "Velvet Hour", true, false);
        s.add.saving = true;
    }),
    ("add-account", |s| add_scene(s, "Velvet Hour", true, false)),
    ("add-waiting", |s| {
        add_scene(s, "", false, false);
        s.add.opening = adding::Opening::Opened;
    }),
    ("add-existing", |s| {
        sample_profiles(s);
        add_scene(s, "Quiet Ember", true, true);
    }),
    ("remove-confirm", |s| {
        sample_profiles(s);
        s.removing = Some(AccountId("p1".into()));
    }),
    ("rename", |s| {
        sample_profiles(s);
        s.edit_nickname(&AccountId("p0".into()));
    }),
    ("load-error", |s| {
        s.load_error = Some(
            r"C:\Users\you\AppData\Roaming\LeagueAccountSwitcher\accounts.json isn't a saved-accounts file this version can read. Saving is off so the file isn't overwritten."
                .into(),
        );
    }),
    ("switch-preparing", |s| {
        sample_profiles(s);
        s.switcher.begin(&AccountId("p2".into()), Mode::SignIn);
    }),
    ("switch-long", |s| {
        sample_profiles(s);
        s.accounts[0].alias = Some("W".repeat(profile::ALIAS_MAX));
        s.accounts[0].game_name = "W".repeat(16);
        s.accounts[0].tag_line = "WWWWW".into();
        let id = AccountId("p0".into());
        s.switcher.begin(&id, Mode::SignIn);
        s.switcher.settle(&id, Outcome::SignIn);
    }),
    ("switch-working", |s| {
        sample_profiles(s);
        s.switcher.begin(&AccountId("p2".into()), Mode::Restore);
    }),
    ("switch-signin", |s| {
        sample_profiles(s);
        let id = AccountId("p2".into());
        s.switcher.begin(&id, Mode::SignIn);
        s.switcher.settle(&id, Outcome::SignIn);
    }),
    ("switch-unsaved", |s| {
        sample_profiles(s);
        let id = AccountId("p1".into());
        s.switcher.begin(&id, Mode::Restore);
        s.switcher.settle(&id, Outcome::Ask(switcher_core::Ask::ReplaceUnsaved { puuid: None }));
        s.busy_with = Some(AccountId("p2".into()));
    }),
    ("switch-match", |s| {
        sample_profiles(s);
        let id = AccountId("p1".into());
        s.switcher.begin(&id, Mode::Restore);
        s.switcher.settle(&id, Outcome::Ask(switcher_core::Ask::CloseMatch));
    }),
    ("switch-wrong", |s| {
        sample_profiles(s);
        let id = AccountId("p2".into());
        s.switcher.begin(&id, Mode::SignIn);
        s.switcher.settle(&id, Outcome::SignIn);
        s.switcher.wrong_account();
        s.switch_error = Some("Riot Client hasn't saved a sign-in. Sign in with \"Stay signed in\" checked and wait for the Riot Client home screen, then try again.".into());
    }),
    ("switch-failed", |s| {
        sample_profiles(s);
        let id = AccountId("p2".into());
        s.switcher.begin(&id, Mode::Restore);
        s.switcher.settle(&id, Outcome::Failed(launcher::NOT_FOUND.into()));
    }),
    ("selected", |s| {
        s.load_demo();
        demo_switch(s, Some(Outcome::SignIn));
    }),
    ("rank", |s| {
        s.load_demo();
        demo_switch(s, Some(Outcome::Ask(switcher_core::Ask::Restart)));
        s.sort = SortOrder::Rank;
    }),
    ("search", |s| {
        s.load_demo();
        s.search = TextEdit::new("eu");
    }),
    ("region", |s| {
        s.load_demo();
        s.region = Some("EUW".into());
    }),
    ("hidden-selection", |s| {
        s.load_demo();
        demo_switch(s, None);
        s.region = Some("KR".into());
    }),
    ("no-matches", |s| {
        s.load_demo();
        s.search = TextEdit::new("nobody here");
    }),
    ("long-names", |s| {
        s.load_demo();
        s.accounts[0].game_name = "Lotusdriftlonger".into();
        s.accounts[0].alias = Some("Climb account for the spring split".into());
        s.accounts[1].game_name = "Quietemberlonger".into();
        s.removing = Some(s.accounts[1].id.clone());
    }),
    ("colored-ranks", |s| {
        s.load_demo();
        s.prefs.update(Pref::ColoredRankText, |p| p.colored_rank_text = true).ok();
        s.sort = SortOrder::Rank;
    }),
    ("record", |s| {
        s.load_demo();
        s.prefs.values.show_record = true;
        s.prefs.values.colored_rank_text = true;
    }),
    ("settings", |s| {
        s.load_demo();
        s.menu_open = true;
        s.prefs.values.decay_alerts = true;
        s.test_notice = Some(Notice::Saved);
    }),
    ("settings-errors", |s| {
        s.load_demo();
        s.menu_open = true;
        s.prefs.values.decay_alerts = true;
        s.save_error = Some("Couldn't save the theme: access is denied.".into());
        s.notify = NotifyStatus::Failed("Windows notifications aren't available here.".into());
        s.startup_status = tray::StartupStatus::Blocked;
    }),
    ("advanced", |s| {
        s.page = Page::Advanced;
        s.key_status = KeyStatus::Missing;
    }),
    ("advanced-filled", |s| {
        s.page = Page::Advanced;
        s.riot_path = TextEdit::new(r"D:\Games\Riot Client");
        s.riot_notice = Some(Notice::Error(paths::RIOT_PATH_ERROR.into()));
        s.prefs.values.league_client_path = Some(r"D:\Games\League of Legends".into());
        s.league_path = TextEdit::new(r"D:\Games\League of Legends");
        s.league_notice = Some(Notice::Saved);
        s.key_status = KeyStatus::Saved;
        s.update = UpdateResult {
            message: "Update available: v2.4.0 (1a2b3c4d).".into(),
            release_page: Some("https://github.com/lovelyheat/league-account-switcher/releases/tag/v2.4.0".into()),
            download: Some(
                "https://github.com/lovelyheat/league-account-switcher/releases/download/v2.4.0/LeagueAccountSwitcher-win-x64.zip"
                    .into(),
            ),
        };
    }),
    ("advanced-errors", |s| {
        s.page = Page::Advanced;
        s.save_error = Some("Couldn't save the Riot Client path: access is denied.".into());
        s.key_status = KeyStatus::Failed("Couldn't save the key: the store stayed locked.".into());
        s.update = UpdateResult::new("Couldn't reach GitHub. Check your connection and try again.");
    }),
];
