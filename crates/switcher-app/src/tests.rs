use std::rc::Rc;
use std::time::Duration;

use rune::{Env, Key, KeyEvent, Mods, Runtime, TitlebarAction};

use super::*;
use crate::alerts::fake::Recorder;
use crate::updates::fake::GitHub;

fn fresh() -> State {
    State::with(SystemTime::now(), TimeZone::system(), Services::offline())
}

/// The fictional accounts the scenes use, never saved.
fn offline() -> State {
    let mut s = fresh();
    s.load_demo();
    s
}

fn runtime_at(state: State, width: f32, height: f32) -> Runtime<State> {
    let mut rt = Runtime::new(state, view, (width, height), Env { system_dark: true, scale: 1.0 });
    rt.frame(0.0);
    rt
}

fn runtime(width: f32) -> Runtime<State> {
    runtime_at(offline(), width, 640.0)
}

fn settle(rt: &mut Runtime<State>) {
    for _ in 0..3 {
        rt.frame(1.0 / 60.0);
    }
}

fn shows(rt: &Runtime<State>, s: &str) -> bool {
    rt.elements().iter().any(|e| e.text.as_deref() == Some(s))
}

fn element(rt: &Runtime<State>, key: &str) -> rune::ElementInfo {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key} is mounted"))
}

fn tap(rt: &mut Runtime<State>, key: &str) {
    rt.frame(1.0);
    let clipped = rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key) && e.visible[3] < e.rect[3]);
    if clipped {
        let key = key.to_owned();
        rt.update(|_, tx| {
            tx.instant();
            tx.scroll_center(key);
        });
        settle(rt);
    }
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} is on screen"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    settle(rt);
}

fn type_text(rt: &mut Runtime<State>, text: &str) {
    for c in text.chars() {
        rt.key(KeyEvent { key: Key::Text(c.to_string()), mods: Mods::default() });
        rt.frame(1.0 / 60.0);
    }
}

fn run_poll(rt: &mut Runtime<State>) -> bool {
    let mut changed = false;
    rt.update(|s, tx| changed = poll(s, 0.0, tx));
    changed
}

/// Runs `poll` until a background job lands, as the waker would.
fn land(rt: &mut Runtime<State>) {
    for _ in 0..400 {
        if run_poll(rt) {
            settle(rt);
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("a background job landed");
}

fn open_menu(rt: &mut Runtime<State>) {
    if !rt.state.menu_open {
        tap(rt, "open-settings");
    }
    assert!(rt.find("settings-menu").is_some());
}

fn open_advanced(rt: &mut Runtime<State>) {
    open_menu(rt);
    tap(rt, "open-advanced");
    assert_eq!(rt.state.page, Page::Advanced);
}

fn target_title(rt: &Runtime<State>) -> Option<String> {
    rt.state.switcher.target().and_then(|id| rt.state.account(id)).map(Account::title)
}

fn begin(rt: &mut Runtime<State>, id: &str) {
    rt.update(|s, _| _ = s.switcher.begin(&AccountId(id.into()), Mode::Restore));
    settle(rt);
}

fn fill(rt: &mut Runtime<State>, key: &str) -> rune::Color {
    rt.frame(1.0);
    element(rt, key).fill
}

fn visible(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key) && e.visible[3] >= e.rect[3] && e.rect[3] > 0.0)
}

#[test]
fn the_switch_target_follows_the_account_through_sort_and_filter_clicks() {
    let mut rt = runtime(860.0);
    begin(&mut rt, "demo-3");
    assert_eq!(target_title(&rt).as_deref(), Some("Velvet Hour"));
    assert_eq!(fill(&mut rt, "account/demo-3"), Theme::dark().surface_selected);

    let row_of = |rt: &Runtime<State>| {
        let shown = list::apply(&rt.state.accounts, &rt.state.query());
        shown.iter().position(|&i| rt.state.accounts[i].id.0 == "demo-3")
    };
    let before = row_of(&rt);
    tap(&mut rt, "sort/Rank");
    assert_eq!(rt.state.sort, SortOrder::Rank);
    assert_ne!(row_of(&rt), before, "the card moved");
    assert_eq!(target_title(&rt).as_deref(), Some("Velvet Hour"));

    tap(&mut rt, "region/KR");
    assert_eq!(row_of(&rt), None);
    assert!(rt.find("switch/demo-3").is_none());
    assert!(rt.find(crate::switching::PANEL).is_some(), "the switch stays open while its card is filtered out");

    tap(&mut rt, "region/all");
    assert!(row_of(&rt).is_some());
    assert_eq!(target_title(&rt).as_deref(), Some("Velvet Hour"));
}

#[test]
fn nickname_edits_follow_sort_and_end_when_the_card_disappears() {
    let mut rt = runtime(860.0);
    tap(&mut rt, "rename/demo-3");
    type_text(&mut rt, "Draft");
    tap(&mut rt, "sort/Rank");
    assert_eq!(rt.state.renaming.as_ref().unwrap().alias.text, "Draft");
    tap(&mut rt, "region/KR");
    assert!(rt.state.renaming.is_none());
    tap(&mut rt, "region/all");
    tap(&mut rt, "rename/demo-3");
    tap(&mut rt, "search");
    type_text(&mut rt, "nonexistent");
    assert!(rt.state.renaming.is_none());
}

#[test]
fn rename_at_the_minimum_size_keeps_keyboard_focus_on_screen() {
    let mut rt = runtime_at(offline(), 380., 360.);
    tap(&mut rt, "rename/demo-3");
    let field = element(&rt, "rename/demo-3/field");
    assert!(field.focused && visible(&rt, "rename/demo-3/field"));
    assert!(field.accessible_name.unwrap().contains("Velvet Hour"));
    press(&mut rt, Key::Escape);
    assert!(element(&rt, "rename/demo-3").focused && visible(&rt, "rename/demo-3"));
}

#[test]
fn typing_in_search_filters_the_list() {
    let mut rt = runtime(860.0);
    tap(&mut rt, "search");
    type_text(&mut rt, "oce");
    assert_eq!(rt.state.search.text, "oce");
    assert!(rt.find("account/demo-6").is_some(), "Tidewatch is stored as OC1");
    assert!(rt.find("account/demo-8").is_some());
    assert!(rt.find("account/demo-1").is_none());
    assert!(shows(&rt, "2 of 10 accounts"));
}

#[test]
fn decay_badges_count_down_when_the_local_day_turns() {
    let eve: SystemTime = "2026-12-20T10:59:50Z".parse::<jiff::Timestamp>().unwrap().try_into().unwrap();
    let auckland = TimeZone::fixed(jiff::tz::offset(13));
    let mut state = State::with(eve, auckland, Services::offline());
    state.load_demo_at(eve);
    let mut rt = Runtime::new(state, view, (860.0, 640.0), Env::new(true, 1.0));
    rt.set_wall_time(eve);
    rt.frame(0.0);
    assert!(shows(&rt, "Decay 12d"));
    assert!(shows(&rt, "Decay 1d"));

    rt.advance_wall_time(Duration::from_secs(20));
    rt.frame(1.0 / 60.0);
    assert!(shows(&rt, "Decay 11d"));
    assert!(shows(&rt, "Decay today"));
    assert!(!shows(&rt, "Decay 12d"));
}

#[test]
fn clear_filters_restores_every_account() {
    let mut rt = runtime(420.0);
    rt.update(|s, _| {
        s.search = TextEdit::new("nobody here");
        s.region = Some("EUW".into());
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.find("account/demo-1").is_none());
    tap(&mut rt, "clear-filters");
    assert_eq!(rt.state.search.text, "");
    assert_eq!(rt.state.region, None);
    assert!(rt.find("account/demo-1").is_some());
}

#[test]
fn settings_open_over_the_list_and_close_without_losing_it() {
    let mut rt = runtime_at(offline(), 860.0, 640.0);
    tap(&mut rt, "sort/Name");
    begin(&mut rt, "demo-7");
    rt.update(|s, _| s.search = TextEdit::new("e"));
    rt.frame(1.0);
    rt.update(|_, tx| tx.scroll_to_instant("accounts", 0.0, 120.0));
    settle(&mut rt);
    let scrolled = rt.scroll_offset_f64("accounts").unwrap().1;
    assert!(scrolled > 0.0, "the list scrolled");
    let card = rt.find("account/demo-7");

    open_menu(&mut rt);
    press(&mut rt, Key::Escape);
    assert!(!rt.state.menu_open);
    assert!(rt.state.switcher.flow().is_some(), "Escape closes the menu, not the switch under it");
    assert!(element(&rt, "open-settings").focused, "focus returns to the gear");

    open_advanced(&mut rt);
    assert!(!rt.state.menu_open);
    assert!(!rt.accessibility_json().to_string().contains("Glasswing"), "the list is hidden behind the page");
    press(&mut rt, Key::Escape);
    assert_eq!(rt.state.page, Page::Accounts);
    assert_eq!(rt.scroll_offset_f64("accounts").unwrap().1, scrolled);
    assert_eq!(rt.find("account/demo-7"), card);
    assert_eq!(rt.state.sort, SortOrder::Name);
    assert_eq!(rt.state.search.text, "e");
    assert_eq!(target_title(&rt).as_deref(), Some("Glasswing"));
    assert!(element(&rt, "open-settings").focused);

    open_advanced(&mut rt);
    tap(&mut rt, "settings-close");
    assert_eq!(rt.state.page, Page::Accounts);
}

#[test]
fn a_press_outside_the_menu_or_on_the_gear_only_closes_it() {
    let mut rt = runtime(860.0);
    open_menu(&mut rt);
    tap(&mut rt, "sort/Name");
    assert!(!rt.state.menu_open);
    assert_ne!(rt.state.sort, SortOrder::Name, "the press that closes the menu does nothing else");
    open_menu(&mut rt);
    tap(&mut rt, "open-settings");
    assert!(!rt.state.menu_open, "the gear closes it too");
}

#[test]
fn the_menu_is_worked_from_the_keyboard_and_fits_small_windows() {
    for (w, h) in [(860.0, 640.0), (420.0, 400.0), (380.0, 360.0)] {
        let mut rt = runtime_at(offline(), w, h);
        open_menu(&mut rt);
        let menu = element(&rt, "settings-menu").rect;
        assert!(menu[0] >= 0.0 && menu[0] + menu[2] <= w && menu[1] + menu[3] <= h, "{menu:?} in {w}x{h}");
        assert!(element(&rt, "theme/System").focused);
        press(&mut rt, Key::Right);
        assert_eq!(rt.state.prefs.values.theme, ColorScheme::Light, "arrows pick a theme");
        press(&mut rt, Key::Tab);
        assert!(element(&rt, "colored-ranks").focused);
        press(&mut rt, Key::Text(" ".into()));
        assert!(rt.state.prefs.values.colored_rank_text);
        tap(&mut rt, "open-advanced");
        assert_eq!(rt.state.page, Page::Advanced, "reachable at {w}x{h}");
    }
}

#[test]
fn wins_and_losses_show_on_cards_only_when_asked() {
    let mut rt = runtime(860.0);
    assert!(rt.find("record").is_none());
    open_menu(&mut rt);
    tap(&mut rt, "show-record");
    press(&mut rt, Key::Escape);
    assert!(shows(&rt, "134W 105L (56%)"));
    let unranked = rt.state.accounts.iter().filter(|a| a.record_text().is_empty()).count();
    assert!(unranked > 0);
    let records = rt.elements().into_iter().filter(|e| e.key.as_deref() == Some("record")).count();
    assert_eq!(records, rt.state.accounts.len() - unranked, "accounts without games stay plain");
}

#[test]
fn theme_changes_apply_live_save_and_keep_the_list() {
    let mut rt = runtime(420.0);
    tap(&mut rt, "region/KR");
    begin(&mut rt, "demo-5");
    assert_eq!(fill(&mut rt, "root"), Theme::dark().bg, "System follows the dark OS setting");

    tap(&mut rt, "open-settings");
    tap(&mut rt, "theme/Light");
    assert_eq!(rt.state.prefs.values.theme, ColorScheme::Light);
    assert_eq!(rt.state.prefs.raw(Pref::Theme).and_then(|v| v.as_str().map(str::to_owned)).as_deref(), Some("light"));
    assert_eq!(fill(&mut rt, "root"), Theme::light().bg);

    press(&mut rt, Key::Escape);
    assert_eq!(fill(&mut rt, "account/demo-5"), Theme::light().surface_selected);
    assert_eq!(rt.state.region.as_deref(), Some("KR"));
    assert_eq!(target_title(&rt).as_deref(), Some("Northwind"));

    tap(&mut rt, "open-settings");
    tap(&mut rt, "theme/System");
    assert_eq!(fill(&mut rt, "root"), Theme::dark().bg);
    rt.set_system_dark(false);
    rt.frame(1.0 / 60.0);
    assert_eq!(fill(&mut rt, "root"), Theme::light().bg);
}

#[test]
fn colored_rank_text_follows_the_tier() {
    let mut rt = runtime(860.0);
    let rank_ink = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .filter(|e| e.key.as_deref() == Some("rank"))
            .filter_map(|e| e.text_color)
            .collect::<Vec<_>>()
    };
    let dim = Theme::dark().text_dim;
    assert!(rank_ink(&rt).contains(&dim), "an account without rank data reads dim");
    assert!(rank_ink(&rt).iter().all(|&c| c == Theme::dark().text || c == dim));
    tap(&mut rt, "open-settings");
    tap(&mut rt, "colored-ranks");
    assert!(rt.state.prefs.values.colored_rank_text);
    press(&mut rt, Key::Escape);
    rt.frame(1.0);
    let inks = rank_ink(&rt);
    assert!(inks.contains(&Theme::dark().rank_text(Some(Tier::Master), true)));
    assert!(inks.contains(&Theme::dark().rank_text(Some(Tier::Diamond), true)));
    assert!(!inks.contains(&Theme::dark().text));
}

const WINDOW_SIZES: &[(f32, f32)] = &[
    (380., 360.),
    (420., 500.),
    (480., 640.),
    (640., 480.),
    (683., 384.),
    (699., 559.),
    (700., 560.),
    (743., 560.),
    (744., 560.),
    (860., 660.),
    (911., 512.),
    (1024., 768.),
    (1280., 720.),
    (1920., 1080.),
    (2560., 1440.),
    (400., 1000.),
];

#[test]
fn cards_keep_region_and_record_and_stay_inside_themselves_at_every_width() {
    let within = |inner: [f32; 4], outer: [f32; 4]| {
        inner[0] >= outer[0] - 0.5
            && inner[1] >= outer[1] - 0.5
            && inner[0] + inner[2] <= outer[0] + outer[2] + 0.5
            && inner[1] + inner[3] <= outer[1] + outer[3] + 0.5
    };
    let apart = |a: [f32; 4], b: [f32; 4]| {
        a[0] + a[2] <= b[0] + 0.5 || b[0] + b[2] <= a[0] + 0.5 || a[1] + a[3] <= b[1] + 0.5 || b[1] + b[3] <= a[1] + 0.5
    };
    for (&(width, height), show_record) in WINDOW_SIZES.iter().flat_map(|size| [(size, false), (size, true)]) {
        let mut state = offline();
        state.prefs.values.show_record = show_record;
        // The longest Riot ID under a nickname: only the Riot ID may give way.
        state.accounts[0].game_name = "Wwwwwwwwwwwwwwww".into();
        state.accounts[0].tag_line = "WWWWW".into();
        state.accounts[0].alias = Some("Smurf with a long nick".into());
        let rt = runtime_at(state, width, height);
        let els = rt.elements();
        for a in &rt.state.accounts {
            let path = format!("#!account%2F{}", a.id.0);
            let card = els.iter().find(|e| e.path.ends_with(&path)).unwrap();
            let inside: Vec<_> = els.iter().filter(|e| e.path.starts_with(&format!("{}/", card.path))).collect();
            let keyed = |k: &str| inside.iter().find(|e| e.key.as_deref() == Some(k)).copied();
            let at = format!("{} at {width}, record {show_record}", a.riot_id());
            for e in inside.iter().filter(|e| e.rect[2] > 0.0 && e.rect[3] > 0.0) {
                assert!(within(e.rect, card.rect), "{} escapes {at}", e.path);
            }
            let rank = keyed("rank").unwrap();
            let actions = ["switch", "rename", "remove"].map(|k| format!("{k}/{}", a.id.0));
            for (i, action) in actions.iter().enumerate() {
                for other in &actions[..i] {
                    assert!(
                        apart(keyed(action).unwrap().rect, keyed(other).unwrap().rect),
                        "{action} overlaps {other} at {at}"
                    );
                }
                assert!(apart(keyed(action).unwrap().rect, rank.rect), "{action} overlaps the rank {at}");
            }
            let right = |r: [f32; 4]| r[0] + r[2];
            let actions_end = actions.iter().map(|k| right(keyed(k).unwrap().rect)).fold(0.0, f32::max);
            assert!(right(card.rect) - actions_end < 20.0, "the buttons float away from the edge {at}");
            let spoken = rank.accessible_name.clone().unwrap_or_default();
            assert!(spoken.starts_with("Solo/Duo: ") && spoken.contains(&a.record_text()), "{spoken}");
            let name = card.accessible_name.clone().unwrap_or_default();
            assert!(name.contains(&a.riot_id()) && name.contains("synced"), "{name}");
            if let Some(region) = a.region_code() {
                assert!(name.contains(&region), "{name}");
                let drawn = inside.iter().find(|e| e.text.as_deref().is_some_and(|t| t.starts_with(&region))).unwrap();
                assert!(!drawn.truncate && within(drawn.rect, card.rect), "{region} fully drawn {at}");
            }
        }
    }
    let rt = runtime(860.0);
    assert!(!shows(&rt, "Solo/Duo") && !shows(&rt, "Sign in once, then switch accounts in one click."));
}

#[test]
fn never_synced_accounts_say_so_and_an_idle_footer_is_omitted() {
    let mut state = fresh();
    sample_profiles(&mut state);
    state.accounts.iter_mut().for_each(|a| a.last_switched_at = None);
    let mut rt = runtime_at(state, 860.0, 640.0);
    let never = rt.elements().into_iter().filter(|e| e.text.as_deref() == Some("Never synced")).count();
    assert_eq!(never, 2, "the two accounts without details");
    assert!(rt.find("footer").is_none(), "nothing switched to and nothing filtered");
    tap(&mut rt, "region/KR");
    assert_eq!(element(&rt, "count").text.as_deref(), Some("1 of 3 accounts"));
}

#[test]
fn toggles_and_the_launch_target_save_one_by_one() {
    let mut rt = runtime(860.0);
    open_menu(&mut rt);
    tap(&mut rt, "auto-sync");
    tap(&mut rt, "launch/Riot Client only");
    let p = &rt.state.prefs.values;
    assert!(!p.auto_sync);
    assert_eq!(p.launch_target, prefs::LaunchTarget::RiotClient);
    assert_eq!(rt.state.prefs.raw(Pref::AutoSync).and_then(|v| v.as_bool()), Some(false));
    assert_eq!(rt.state.prefs.raw(Pref::DecayAlerts), None, "untouched preferences stay unset");
}

#[test]
fn a_path_override_must_name_the_client() {
    let mut rt = runtime(860.0);
    open_advanced(&mut rt);
    tap(&mut rt, "riot-path");
    type_text(&mut rt, r"Z:\nowhere\Riot Client");
    tap(&mut rt, "riot-path/save");
    assert_eq!(rt.state.riot_notice, Some(Notice::Error(paths::RIOT_PATH_ERROR.into())));
    assert_eq!(rt.state.prefs.values.riot_client_path, None);
    assert!(shows(&rt, paths::RIOT_PATH_ERROR));

    assert!(rt.find("league-path/save").is_none(), "nothing typed, nothing to save");
    rt.update(|s, _| {
        s.prefs.values.league_client_path = Some(r"Z:\nowhere\League".into());
        s.league_path = TextEdit::new(r"Z:\nowhere\League");
    });
    settle(&mut rt);
    tap(&mut rt, "league-path/clear");
    assert_eq!(rt.state.league_notice, Some(Notice::Saved));
    assert_eq!(rt.state.prefs.values.league_client_path, None);
    assert!(rt.state.league_path.text.is_empty());
}

#[test]
fn a_picked_folder_is_checked_and_saved_at_once() {
    let dir = std::env::temp_dir().join(format!("switcher-pick-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut rt = runtime(860.0);
    open_advanced(&mut rt);

    tap(&mut rt, "league-path/choose");
    rt.resolve_file_dialog(None).unwrap();
    settle(&mut rt);
    assert_eq!(rt.state.league_notice, None, "cancelling changes nothing");

    tap(&mut rt, "league-path/choose");
    rt.resolve_file_dialog(Some(dir.clone())).unwrap();
    settle(&mut rt);
    assert_eq!(rt.state.league_notice, Some(Notice::Error(paths::LEAGUE_PATH_ERROR.into())));
    assert_eq!(rt.state.prefs.values.league_client_path, None);

    std::fs::write(dir.join(paths::LEAGUE_CLIENT_EXE), "").unwrap();
    tap(&mut rt, "league-path/choose");
    rt.resolve_file_dialog(Some(dir.clone())).unwrap();
    settle(&mut rt);
    assert_eq!(rt.state.league_notice, Some(Notice::Saved));
    assert_eq!(rt.state.prefs.values.league_client_path.as_deref(), dir.to_str());

    tap(&mut rt, "league-path/clear");
    for reopened in [false, true] {
        tap(&mut rt, "league-path/choose");
        rt.update(|s, _| s.show_accounts());
        settle(&mut rt);
        if reopened {
            open_advanced(&mut rt);
        }
        rt.resolve_file_dialog(Some(dir.clone())).unwrap();
        settle(&mut rt);
        assert_eq!(rt.state.prefs.values.league_client_path, None, "the page it was picked for is gone");
        if !reopened {
            open_advanced(&mut rt);
        }
    }
    std::fs::remove_dir_all(&dir).ok();
}

fn with_recorder() -> (State, Rc<Recorder>) {
    let recorder = Rc::new(Recorder::default());
    let services = Services { notifier: Box::new(recorder.clone()), ..Services::offline() };
    let mut state = State::with(SystemTime::now(), TimeZone::system(), services);
    state.load_demo();
    (state, recorder)
}

#[test]
fn decay_alerts_set_up_only_when_asked_and_test_on_demand() {
    let (state, recorder) = with_recorder();
    let mut rt = runtime_at(state, 860.0, 640.0);
    run_poll(&mut rt);
    assert_eq!(*recorder.set_ups.borrow(), 0, "nothing registers at startup");

    open_menu(&mut rt);
    tap(&mut rt, "decay-alerts");
    assert!(rt.state.prefs.values.decay_alerts);
    assert_eq!(*recorder.set_ups.borrow(), 1);
    assert_eq!(rt.state.notify, NotifyStatus::Ready);

    run_poll(&mut rt);
    assert!(recorder.posted.borrow().is_empty(), "demo accounts never raise a reminder");

    tap(&mut rt, "test-notification");
    let posted = recorder.posted.borrow();
    assert_eq!(posted.as_slice(), [Toast::test()]);
    assert_eq!(rt.state.prefs.values.last_decay_alert, None, "a test doesn't count toward the daily limit");
    assert!(element(&rt, "test-status").text.unwrap().starts_with("Test sent"));
}

#[test]
fn saved_accounts_get_one_grouped_reminder_a_day() {
    let (mut state, recorder) = with_recorder();
    state.accounts_are_demo = false;
    state.prefs.update(Pref::DecayAlerts, |p| p.decay_alerts = true).unwrap();
    let start = SystemTime::now();
    let mut rt = runtime_at(state, 860.0, 640.0);
    rt.set_wall_time(start);
    run_poll(&mut rt);
    {
        let posted = recorder.posted.borrow();
        assert_eq!(posted.len(), 1);
        assert_eq!(posted[0].body, "Glasswing#JGL may lose LP today (+2 more at risk). Check Solo/Duo in League.");
    }
    let sent = rt.state.prefs.values.last_decay_alert.expect("the reminder time is saved");

    rt.advance_wall_time(Duration::from_secs(23 * 3_600));
    run_poll(&mut rt);
    assert_eq!(recorder.posted.borrow().len(), 1);

    rt.advance_wall_time(Duration::from_secs(3_600));
    run_poll(&mut rt);
    assert_eq!(recorder.posted.borrow().len(), 2);
    assert_eq!(rt.state.prefs.values.last_decay_alert, Some(sent + 24 * 3_600));
}

#[test]
fn updates_reach_github_only_when_asked() {
    let github = Arc::new(GitHub::new(&[
        r#"{"tag_name":"v2.0","assets":[{"name":"LeagueAccountSwitcher-win-x64.zip","state":"uploaded"}]}"#,
        r#"[{"sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}]"#,
        r#"{"status":"ahead"}"#,
    ]));
    let services = Services { transport: github.clone(), ..Services::offline() };
    let mut rt = runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0);
    open_advanced(&mut rt);
    run_poll(&mut rt);
    assert!(github.paths().is_empty(), "opening settings sends nothing");
    assert!(shows(&rt, updates::IDLE));

    tap(&mut rt, "check-updates");
    land(&mut rt);
    assert_eq!(github.paths()[0], "/releases/latest");
    if updates::build_commit().is_some() {
        assert!(shows(&rt, "Update available: v2.0 (bbbbbbbb)."));
        assert!(rt.find("update/download").is_some());
    }
    assert!(rt.find("update/release").is_some());
}

#[test]
fn the_api_key_lives_in_the_credential_store_only() {
    let mut rt = runtime(860.0);
    rt.update(|s, _| s.read_key());
    land(&mut rt);
    assert_eq!(rt.state.key_status, KeyStatus::Missing);

    open_advanced(&mut rt);
    assert!(element(&rt, "api-key/save").disabled, "nothing to save yet");
    tap(&mut rt, "api-key");
    type_text(&mut rt, "RGAPI-secret-123");
    let tree = rt.accessibility_json().to_string();
    assert!(!tree.contains("secret-123"), "the key never reaches the accessibility tree");
    assert!(!rt.elements().iter().any(|e| e.text.as_deref().is_some_and(|t| t.contains("secret"))));

    tap(&mut rt, "api-key/save");
    land(&mut rt);
    assert_eq!(rt.state.key_status, KeyStatus::Saved);
    assert!(rt.state.api_key.is_empty(), "the field forgets the key once it's saved");
    let stored = rt.state.credentials.read(apikey::SERVICE).unwrap().unwrap();
    assert_eq!(stored.secret(), b"RGAPI-secret-123");
    for pref in Pref::ALL {
        let raw = rt.state.prefs.raw(pref).map(|v| v.to_string()).unwrap_or_default();
        assert!(!raw.contains("secret"), "{pref:?}");
    }

    tap(&mut rt, "api-key/remove");
    land(&mut rt);
    assert_eq!(rt.state.key_status, KeyStatus::Missing);
    assert_eq!(rt.state.credentials.read(apikey::SERVICE).unwrap(), None);
}

#[test]
fn the_titlebar_drags_and_double_clicks_like_a_native_one() {
    let mut rt = runtime(860.0);
    let (x, y) = rt.find("titlebar").unwrap();
    rt.pointer_down(x, y);
    assert_eq!(rt.take_titlebar_action(), Some(TitlebarAction::Drag));
    rt.pointer_up(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(1.0 / 60.0);
    let mut actions = Vec::new();
    while let Some(a) = rt.take_titlebar_action() {
        actions.push(a);
    }
    assert!(actions.contains(&TitlebarAction::DoubleClick), "{actions:?}");

    rt.set_chrome_insets(rune::ChromeInsets::new(0.0, 138.0, TITLEBAR_H));
    rt.frame(1.0 / 60.0);
    let tag = rt.find("demo-tag").unwrap();
    assert!(tag.0 < 860.0 - 138.0, "the caption buttons keep their space");
    tap(&mut rt, "open-settings");
    assert!(rt.find("settings-menu").is_some(), "the settings button is not part of the drag band");
}

#[test]
fn scene_controls_fit_and_can_be_scrolled_into_view() {
    for &(name, scene) in SCENES {
        for &(w, h) in WINDOW_SIZES {
            let mut state = fresh();
            scene(&mut state);
            let mut rt = runtime_at(state, w, h);
            let at = format!("{name} at {w}x{h}");
            assert!(rt.find("titlebar").is_some(), "{at}");
            let elements = rt.elements();
            let controls = elements.iter().filter(|e| e.focusable && e.rect[2] > 0.0 && !e.inert).collect::<Vec<_>>();
            for (i, e) in controls.iter().enumerate() {
                let [x, _, width, height] = e.rect;
                assert!(x >= -0.5 && x + width <= w + 0.5, "{} outside {at}: {:?}", e.path, e.rect);
                for other in &controls[..i] {
                    let [x, y, width, height] = e.visible;
                    let [ox, oy, ow, oh] = other.visible;
                    if height == 0.0 || oh == 0.0 {
                        continue;
                    }
                    assert!(
                        x + width <= ox + 0.5 || ox + ow <= x + 0.5 || y + height <= oy + 0.5 || oy + oh <= y + 0.5,
                        "{} overlaps {} in {at}",
                        e.path,
                        other.path
                    );
                }
                let Some(key) = &e.key else { continue };
                if e.visible[3] < height {
                    rt.update(|_, tx| {
                        tx.instant();
                        tx.scroll_center(key.clone());
                    });
                    settle(&mut rt);
                    assert!(visible(&rt, key), "{key} unreachable in {at}");
                }
            }
        }
    }
}

#[test]
fn the_app_renders_in_the_bundled_font() {
    let mut rt = App::new_with(spec(), offline).headless_runtime((860.0, 660.0), Env::new(true, 1.0));
    rt.frame(0.0);
    for label in ["Accounts", "Add account", "Master 318 LP", "Decay 12d"] {
        let e =
            rt.elements().into_iter().find(|e| e.text.as_deref() == Some(label)).unwrap_or_else(|| panic!("{label}"));
        assert_eq!(e.text_style.and_then(|s| s.family).as_deref(), Some(typeface::FAMILY), "{label}");
    }
}

mod switching {
    use std::path::PathBuf;
    use std::sync::mpsc;

    use super::*;
    use crate::riot::fake::Host;
    use crate::riot::launcher::fake::Fake;
    use switcher_core::session::Secret;

    const P1: &str = "aaaaaaaa-0000-0000-0000-000000000001";
    const P2: &str = "bbbbbbbb-0000-0000-0000-000000000002";
    const STRANGER: &str = "cccccccc-0000-0000-0000-000000000003";

    fn sign_in(puuid: &str) -> Vec<u8> {
        format!("riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: \"ssid\"\n                value: \"t\"\n            -   name: \"sub\"\n                value: \"{puuid}\"\n").into_bytes()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("switcher-flow-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(store::FILE)
    }

    /// A window over profiles stored at `path`, with a launcher that starts nothing real.
    fn app_at(path: &std::path::Path, fake: Arc<Fake>, width: f32) -> Runtime<State> {
        app_with(path, fake, Arc::new(Host::default()), width)
    }

    /// The same, over a fake Riot Client folder and process list.
    fn app_with(path: &std::path::Path, fake: Arc<Fake>, host: Arc<Host>, width: f32) -> Runtime<State> {
        let (profiles, loaded) = ProfileStore::at(path);
        let services = Services { profiles, loaded, launcher: fake, riot: host, ..Services::offline() };
        runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), width, 640.0)
    }

    fn save_sign_in(rt: &mut Runtime<State>, id: &str, puuid: &str) {
        rt.state.sessions.save(&AccountId(id.into()), &Secret::new(sign_in(puuid))).unwrap();
        settle(rt);
    }

    /// Saves a profile the way an earlier add would have left it, without a sign-in.
    fn add(rt: &mut Runtime<State>, riot_id: &str, region: &str, alias: &str) {
        let draft = profile::Draft { riot_id: riot_id.into(), region: region.into(), alias: alias.into() };
        rt.update(move |s, _| {
            let id = store::new_id(&s.accounts, s.accounts.len() as u128 + 1);
            let mut next = s.accounts.clone();
            next.push(profile::validate(&draft, &s.accounts).unwrap().into_account(id, 0));
            s.commit(next).unwrap();
        });
        settle(rt);
    }

    fn id_of(rt: &Runtime<State>, riot_id: &str) -> String {
        rt.state.accounts.iter().find(|a| a.riot_id() == riot_id).map(|a| a.id.0.clone()).expect(riot_id)
    }

    fn step(rt: &Runtime<State>) -> Option<Step> {
        rt.state.switcher.flow().map(|f| f.step.clone())
    }

    use switcher_core::switch::{Ask, Step};

    #[test]
    fn an_ordinary_launch_shows_an_empty_list_not_demo_accounts() {
        let mut rt = app_at(&scratch("empty"), Arc::new(Fake::installed()), 860.0);
        assert!(shows(&rt, "No saved accounts yet"));
        assert!(rt.find("demo-tag").is_none());
        assert!(rt.find("search").is_none(), "no filters over an empty list");
        assert!(rt.find("footer").is_none(), "no footer under an empty list");
        tap(&mut rt, "add-first");
        press(&mut rt, Key::Escape);
        assert!(!rt.state.add.open);
        assert!(element(&rt, "add-first").focused);
    }

    #[test]
    fn added_profiles_persist_across_a_restart_and_filters_follow_them() {
        let path = scratch("restart");
        let fake = Arc::new(Fake::installed());
        let mut rt = app_at(&path, fake.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "Main");
        let id = id_of(&rt, "Paper Crane#ORI");
        assert!(rt.find("regions").is_none(), "one region needs no filter");

        add(&mut rt, "Northwind#KR1", "KR", "");
        assert!(rt.find("region/KR").is_some() && rt.find("region/EUW").is_some());
        tap(&mut rt, "search");
        type_text(&mut rt, "main");
        assert!(shows(&rt, "1 of 2 accounts"));

        drop(rt);
        let rt = app_at(&path, fake.clone(), 860.0);
        assert_eq!(rt.state.accounts.len(), 2);
        assert!(rt.find(&format!("account/{id}")).is_some());
        assert!(shows(&rt, "Main"));
        assert_eq!(fake.starts(), 0, "adding profiles starts nothing");
    }

    #[test]
    fn removing_asks_first_and_drops_an_unused_region_filter() {
        let path = scratch("remove");
        let mut rt = app_at(&path, Arc::new(Fake::installed()), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Northwind#KR1", "KR", "");
        let kr = id_of(&rt, "Northwind#KR1");
        tap(&mut rt, "region/KR");

        tap(&mut rt, &format!("remove/{kr}"));
        assert!(element(&rt, &format!("remove/{kr}/keep")).focused, "focus goes to the safe choice");
        press(&mut rt, Key::Escape);
        assert_eq!(rt.state.accounts.len(), 2, "Escape keeps it");

        tap(&mut rt, &format!("remove/{kr}"));
        tap(&mut rt, &format!("remove/{kr}/yes"));
        assert_eq!(rt.state.accounts.len(), 1);
        assert_eq!(rt.state.region, None, "the KR filter went with the last KR account");
        assert!(rt.find("regions").is_none());
        assert_eq!(ProfileStore::at(&path).1.unwrap().len(), 1);

        let euw = id_of(&rt, "Paper Crane#ORI");
        tap(&mut rt, &format!("remove/{euw}"));
        tap(&mut rt, &format!("remove/{euw}/yes"));
        assert!(shows(&rt, "No saved accounts yet"));
        assert!(element(&rt, "add-first").focused);
    }

    #[test]
    fn a_nickname_can_be_added_changed_and_cleared_later() {
        let path = scratch("rename");
        let mut rt = app_at(&path, Arc::new(Fake::installed()), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "Main");
        add(&mut rt, "Northwind#KR1", "KR", "");
        let (id, other) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Northwind#KR1"));
        let open = format!("rename/{id}");
        let saved = |id: &str| {
            let all = ProfileStore::at(&path).1.unwrap();
            all.into_iter().find(|a| a.id.0 == id).unwrap().alias
        };

        tap(&mut rt, &open);
        assert!(element(&rt, &format!("{open}/field")).focused);
        type_text(&mut rt, "Climb");
        press(&mut rt, Key::Escape);
        assert!(rt.state.renaming.is_none() && shows(&rt, "Main"), "Escape keeps the old nickname");
        assert!(element(&rt, &open).focused);

        tap(&mut rt, &open);
        type_text(&mut rt, " Climb ");
        press(&mut rt, Key::Enter);
        assert!(shows(&rt, "Climb"), "typing replaces the old nickname");
        assert_eq!(saved(&id).as_deref(), Some("Climb"));

        tap(&mut rt, "search");
        type_text(&mut rt, "Climb");
        tap(&mut rt, &open);
        press(&mut rt, Key::Backspace);
        tap(&mut rt, &format!("{open}/save"));
        assert_eq!(saved(&id), None, "an empty field clears it");
        assert!(element(&rt, "search").focused);
        tap(&mut rt, "clear-filters");
        assert!(shows(&rt, "Paper Crane"));

        let open = format!("rename/{other}");
        tap(&mut rt, &open);
        type_text(&mut rt, &"x".repeat(profile::ALIAS_MAX + 1));
        tap(&mut rt, &format!("{open}/save"));
        assert!(element(&rt, &format!("{open}/error")).text.unwrap().contains("32 characters"));
        assert_eq!(saved(&other), None);
        tap(&mut rt, &format!("remove/{id}"));
        assert!(rt.state.renaming.is_none(), "one card asks at a time");
    }

    #[test]
    fn a_first_sign_in_starts_once_and_saves_only_after_a_yes() {
        let path = scratch("first");
        let (open, gate) = mpsc::channel();
        let fake = Arc::new(Fake { gate: Some(gate).into(), ..Fake::installed() });
        let host = Arc::new(Host::with(|w| w.bak = true));
        let mut rt = app_with(&path, fake.clone(), host.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        assert!(shows(&rt, "Sign in") && !shows(&rt, "Switch"));

        tap(&mut rt, &format!("switch/{id}"));
        tap(&mut rt, &format!("switch/{id}"));
        assert_eq!(step(&rt), Some(Step::Working));
        assert!(rt.find("switch/cancel").is_none(), "no cancel while Riot's files change");
        open.send(()).unwrap();
        open.send(()).unwrap();
        land(&mut rt);
        std::thread::sleep(Duration::from_millis(50));
        assert!(!run_poll(&mut rt), "a double click doesn't queue a second start");
        assert_eq!(fake.starts(), 1);
        assert!(!host.w().bak, "Riot's sign-in is cleared for the new one");
        assert_eq!(step(&rt), Some(Step::SignIn));
        assert_eq!(rt.state.accounts[0].last_switched_at, None, "starting the client proves nothing");

        tap(&mut rt, "switch/confirm");
        assert!(element(&rt, "switch/error").text.unwrap().starts_with("Riot Client hasn't saved a sign-in"));
        assert!(!rt.state.has_sign_in(&AccountId(id.clone())));

        tap(&mut rt, "switch/wrong");
        assert!(element(&rt, "switch/status").text.unwrap().starts_with("Nothing was saved."));

        host.w().file = Some(sign_in(P1));
        tap(&mut rt, "switch/confirm");
        assert!(rt.state.switcher.flow().is_none());
        assert!(rt.state.has_sign_in(&AccountId(id.clone())));
        assert_eq!(rt.state.accounts[0].puuid.as_deref(), Some(P1));
        assert!(shows(&rt, "Last switched to Paper Crane#ORI · just now"));
        assert!(shows(&rt, "Switch") && !shows(&rt, "Sign in"));
        let saved = &ProfileStore::at(&path).1.unwrap()[0];
        assert_eq!((saved.puuid.as_deref(), saved.last_switched_at), (Some(P1), rt.state.accounts[0].last_switched_at));
        assert_eq!(fake.starts(), 1);
    }

    #[test]
    fn a_sign_in_that_belongs_to_another_profile_is_not_saved() {
        let host = Arc::new(Host::default());
        let mut rt = app_with(&scratch("other"), Arc::new(Fake::installed()), host.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        rt.update(|s, _| s.accounts.iter_mut().find(|x| x.id.0 == a).unwrap().puuid = Some(P1.into()));
        tap(&mut rt, &format!("switch/{b}"));
        land(&mut rt);
        host.w().file = Some(sign_in(P1));
        tap(&mut rt, "switch/confirm");
        assert!(element(&rt, "switch/error").text.unwrap().contains("signed in as Paper Crane#ORI"));
        assert!(!rt.state.has_sign_in(&AccountId(b)));
    }

    #[test]
    fn a_saved_sign_in_switches_in_one_click() {
        let host = Arc::new(Host::with(|w| {
            w.file = Some(sign_in(P1));
            w.running.insert("RiotClientServices".into());
        }));
        let fake = Arc::new(Fake::installed());
        let mut rt = app_with(&scratch("one-click"), fake.clone(), host.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        rt.update(|s, _| s.accounts.iter_mut().find(|x| x.id.0 == a).unwrap().puuid = Some(P1.into()));
        save_sign_in(&mut rt, &b, P2);
        assert!(shows(&rt, "Switch") && shows(&rt, "Sign in"), "one of each");

        tap(&mut rt, &format!("switch/{b}"));
        land(&mut rt);
        assert!(rt.state.switcher.flow().is_none(), "nothing to confirm");
        assert_eq!(host.w().file, Some(sign_in(P2)));
        assert!(host.w().killed.contains("RiotClientServices"));
        assert_eq!(fake.starts(), 1);
        let saved_a = rt.state.sessions.load(&AccountId(a)).unwrap().unwrap();
        assert_eq!(saved_a.bytes(), sign_in(P1), "the outgoing sign-in is kept");
        let b_now = rt.state.accounts.iter().find(|x| x.id.0 == b).unwrap();
        assert_eq!(b_now.puuid.as_deref(), Some(P2));
        assert!(b_now.last_switched_at.is_some());
        assert!(element(&rt, "list-notice").text.unwrap().starts_with("Switched to Quiet Ember#MID"));
    }

    #[test]
    fn questions_wait_for_an_answer_and_cancel_changes_nothing() {
        let host = Arc::new(Host::with(|w| {
            w.file = Some(sign_in(STRANGER));
            w.running.insert(riot::GAME.into());
        }));
        let fake = Arc::new(Fake::installed());
        let mut rt = app_with(&scratch("ask"), fake.clone(), host.clone(), 420.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        save_sign_in(&mut rt, &id, P1);

        tap(&mut rt, &format!("switch/{id}"));
        land(&mut rt);
        assert_eq!(step(&rt), Some(Step::Ask(Ask::CloseMatch)));
        tap(&mut rt, "switch/cancel");
        assert!(rt.state.switcher.flow().is_none());
        assert!(host.w().calls.is_empty(), "cancel closes nothing");
        assert_eq!(fake.starts(), 0);

        tap(&mut rt, &format!("switch/{id}"));
        land(&mut rt);
        tap(&mut rt, "switch/agree");
        land(&mut rt);
        assert_eq!(step(&rt), Some(Step::Ask(Ask::ReplaceUnsaved { puuid: Some(STRANGER.into()) })));
        assert!(host.w().calls.is_empty(), "still nothing closed");
        tap(&mut rt, "switch/agree");
        land(&mut rt);
        assert!(rt.state.switcher.flow().is_none());
        assert_eq!(host.w().file, Some(sign_in(P1)));
        assert!(host.w().killed.contains(riot::GAME));
        assert_eq!(fake.starts(), 1);
    }

    #[test]
    fn another_switch_waits_for_the_open_one() {
        let fake = Arc::new(Fake::installed());
        let mut rt = app_at(&scratch("busy"), fake.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        tap(&mut rt, &format!("switch/{a}"));
        land(&mut rt);
        tap(&mut rt, &format!("switch/{b}"));
        assert!(element(&rt, "switch/busy").text.unwrap().contains("Quiet Ember"));
        assert_eq!(rt.state.switcher.target().map(|id| id.0.clone()), Some(a.clone()));
        assert_eq!(fake.starts(), 1);

        tap(&mut rt, &format!("remove/{a}"));
        tap(&mut rt, &format!("remove/{a}/yes"));
        assert!(rt.state.switcher.flow().is_none(), "removing the target ends its switch");
    }

    #[test]
    fn removing_a_profile_deletes_its_sign_in() {
        let mut rt = app_at(&scratch("remove-sign-in"), Arc::new(Fake::installed()), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        save_sign_in(&mut rt, &id, P1);
        tap(&mut rt, &format!("remove/{id}"));
        tap(&mut rt, &format!("remove/{id}/yes"));
        assert!(!rt.state.has_sign_in(&AccountId(id)));
    }

    #[test]
    fn failures_explain_and_retry_and_bad_paths_never_start() {
        let fake = Arc::new(Fake { client: None, ..Fake::installed() });
        let mut rt = app_at(&scratch("failed"), fake.clone(), 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        save_sign_in(&mut rt, &id, P1);
        rt.update(|s, _| {
            s.prefs.update(Pref::RiotClientPath, |p| p.riot_client_path = Some(r"Z:\gone".into())).unwrap()
        });
        tap(&mut rt, &format!("switch/{id}"));
        land(&mut rt);
        assert_eq!(step(&rt), Some(Step::Failed(launcher::BAD_OVERRIDE.into())));
        assert!(rt.find("switch/confirm").is_none());
        assert!(rt.find("switch/sign-in").is_some(), "a failed restore offers a fresh sign-in");

        rt.update(|s, _| s.prefs.update(Pref::RiotClientPath, |p| p.riot_client_path = None).unwrap());
        tap(&mut rt, "switch/retry");
        land(&mut rt);
        assert_eq!(step(&rt), Some(Step::Failed(launcher::NOT_FOUND.into())));
        assert_eq!(fake.starts(), 0);

        tap(&mut rt, "switch/settings");
        assert_eq!(rt.state.page, Page::Advanced);
        assert!(element(&rt, "riot-path").focused, "straight to the setting that needs fixing");
        press(&mut rt, Key::Escape);
        assert!(rt.state.switcher.flow().is_some(), "the switch waits behind settings");
    }

    #[test]
    fn import_copies_the_windows_apps_accounts_and_sign_ins_read_only() {
        let win = scratch("windows-app").parent().unwrap().join("LeagueAccountSwitcher");
        std::fs::create_dir_all(win.join("sessions")).unwrap();
        let accounts = format!(
            r#"[{{"Id":"1f8fa8b15a324db995a19c0dbcd51b07","GameName":"Paper Crane","TagLine":"ORI","Region":"EUW","Puuid":"{P1}","Alias":"Main"}},
               {{"Id":"2b6d5b5872894ba79239cb140b0de1f1","GameName":"Quiet Ember","TagLine":"MID","Region":"KR","Puuid":null}},
               {{"Id":"..\\escape","GameName":"Bad","TagLine":"ID1","Region":"EUW"}}]"#
        );
        std::fs::write(win.join("accounts.json"), &accounts).unwrap();
        let sealed = switcher_win::protect(&sign_in(P1), b"LeagueAccountSwitcher.SessionStore.v1").unwrap();
        std::fs::write(win.join("sessions").join("1f8fa8b15a324db995a19c0dbcd51b07.bin"), &sealed).unwrap();

        let path = scratch("import");
        let (profiles, loaded) = ProfileStore::at(&path);
        let services = Services { profiles, loaded, windows_app: Some(win.clone()), ..Services::offline() };
        let mut rt = runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0);
        tap(&mut rt, "import");
        assert_eq!(rt.state.accounts.len(), 3, "the bad id is imported as a profile but can't hold a sign-in");
        let main = rt.state.accounts.iter().find(|a| a.riot_id() == "Paper Crane#ORI").unwrap();
        assert_eq!((main.alias.as_deref(), main.puuid.as_deref()), (Some("Main"), Some(P1)));
        assert_eq!(rt.state.sessions.load(&main.id).unwrap().unwrap().bytes(), sign_in(P1));
        assert!(element(&rt, "list-notice").text.unwrap().contains("1 with a saved sign-in"));
        assert_eq!(std::fs::read_to_string(win.join("accounts.json")).unwrap(), accounts, "read only");

        rt.update(|s, tx| s.import_windows_app(tx.wall_time()));
        assert_eq!(rt.state.accounts.len(), 3, "a second import adds nothing");

        let id = AccountId("1f8fa8b15a324db995a19c0dbcd51b07".into());
        tap(&mut rt, &format!("remove/{}", id.0));
        tap(&mut rt, &format!("remove/{}/yes", id.0));
        assert!(!rt.state.sessions.has(&id));
        let said = element(&rt, "list-notice").text.unwrap();
        assert!(said.contains(r"%LOCALAPPDATA%\LeagueAccountSwitcher"), "{said}");
        assert!(win.join("sessions").join(format!("{}.bin", id.0)).exists(), "only named, never deleted");
        let bad = rt.state.accounts.iter().find(|a| a.riot_id() == "Bad#ID1").unwrap().id.clone();
        rt.update(|s, tx| {
            s.ask_remove(&bad, tx);
            s.confirm_remove(tx);
        });
        assert_eq!(rt.state.accounts.len(), 1, "a profile that can't hold a sign-in can still go");

        let (profiles, loaded) = ProfileStore::unavailable();
        let services = Services { profiles, loaded, windows_app: Some(win), ..Services::offline() };
        let mut state = State::with(SystemTime::now(), TimeZone::system(), services);
        state.import_windows_app(SystemTime::now());
        assert!(state.accounts.is_empty() && !state.sessions.has(&id), "a failed import leaves no sign-in behind");
    }

    #[test]
    fn an_account_stays_listed_when_its_sign_in_cant_be_deleted() {
        let dir = scratch("remove-blocked").parent().unwrap().join("sessions");
        let services = Services { sessions: Arc::new(SessionStore::at(&dir)), ..Services::offline() };
        let mut rt = runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "Main");
        let id = id_of(&rt, "Paper Crane#ORI");
        // A folder where the file should be: Windows refuses to delete it as a file.
        let file = dir.join(format!("{}.bin", id));
        std::fs::create_dir_all(&file).unwrap();
        tap(&mut rt, &format!("remove/{}", id));
        tap(&mut rt, &format!("remove/{}/yes", id));
        assert_eq!(rt.state.accounts.len(), 1);
        assert!(element(&rt, "list-notice").text.unwrap().starts_with("Paper Crane#ORI wasn't removed."));
        std::fs::remove_dir(&file).unwrap();
        tap(&mut rt, &format!("remove/{}/yes", id));
        assert!(rt.state.accounts.is_empty(), "trying again works");
    }

    /// Running clients that answer with whatever the test last set.
    #[derive(Default)]
    struct Clients(std::sync::Mutex<crate::riot::live::Live>);

    impl Clients {
        fn set(&self, f: impl FnOnce(&mut crate::riot::live::Live)) {
            f(&mut self.0.lock().unwrap());
        }
    }

    impl crate::riot::live::Source for Clients {
        fn fetch(&self, _: Option<&str>, _: switcher_core::Day, now: i64) -> crate::riot::live::Live {
            let mut live = self.0.lock().unwrap().clone();
            if let Some(s) = &mut live.snapshot {
                s.fetched_at = now;
            }
            live
        }
    }

    fn snapshot(puuid: &str, level: u32) -> switcher_core::sync::Snapshot {
        switcher_core::sync::Snapshot {
            puuid: puuid.into(),
            game_name: String::new(),
            tag_line: String::new(),
            level: Some(level),
            icon: Some(29),
            region: Some("EUW".into()),
            rank: None,
            fetched_at: 0,
        }
    }

    fn app_live(
        path: &std::path::Path,
        host: Arc<Host>,
        clients: Arc<Clients>,
        windows_app: Option<PathBuf>,
    ) -> Runtime<State> {
        let (profiles, loaded) = ProfileStore::at(path);
        let services = Services {
            profiles,
            loaded,
            launcher: Arc::new(Fake::installed()),
            riot: host,
            live: Some(clients),
            windows_app,
            ..Services::offline()
        };
        runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0)
    }

    fn with_puuid(rt: &mut Runtime<State>, id: &str, puuid: &str) {
        let id = id.to_owned();
        let puuid = puuid.to_owned();
        rt.update(move |s, _| s.accounts.iter_mut().find(|x| x.id.0 == id).unwrap().puuid = Some(puuid));
    }

    /// Riot Client signed in as `puuid`, naming it `name#tag` on EUW.
    fn signed_in_as(l: &mut crate::riot::live::Live, puuid: &str, name: &str, tag: &str) {
        l.riot_client = Some(crate::riot::live::Login { signed_in: true, puuid: Some(puuid.into()) });
        l.snapshot = Some(switcher_core::sync::Snapshot {
            game_name: name.into(),
            tag_line: tag.into(),
            ..snapshot(puuid, 120)
        });
    }

    /// Runs one probe now and lands it.
    fn probe(rt: &mut Runtime<State>) {
        rt.update(|s, _| s.next_probe = None);
        run_poll(rt);
        while rt.state.probe_job.is_busy() {
            std::thread::sleep(Duration::from_millis(5));
            run_poll(rt);
        }
        settle(rt);
    }

    /// Waits for the clean sign-in the add panel started.
    fn land_add(rt: &mut Runtime<State>) {
        for _ in 0..400 {
            run_poll(rt);
            if !rt.state.add_job.is_busy() && rt.state.add.opening != adding::Opening::Working {
                settle(rt);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the clean sign-in landed");
    }

    /// Saves the detected account and waits for the save to land.
    fn save(rt: &mut Runtime<State>) {
        tap(rt, "add/save");
        for _ in 0..400 {
            run_poll(rt);
            if !rt.state.save_job.is_busy() && !rt.state.add.saving {
                settle(rt);
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the save landed");
    }

    fn status(rt: &Runtime<State>) -> String {
        element(rt, "add/status").text.unwrap()
    }

    #[test]
    fn add_finds_the_signed_in_account_and_saves_it_without_typing() {
        let path = scratch("add-detect");
        let host = Arc::new(Host::with(|w| w.file = Some(sign_in(P1))));
        let clients = Arc::new(Clients::default());
        clients.set(|l| signed_in_as(l, P1, "Paper Crane", "ORI"));
        let mut rt = app_live(&path, host, clients, None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);

        tap(&mut rt, "add-first");
        assert!(rt.find("add/riot-id").is_none(), "nothing to type");
        assert_eq!(status(&rt), "Looking for a signed-in Riot account…");
        assert!(rt.find("add/save").is_none(), "nothing to save yet");
        probe(&mut rt);
        assert_eq!(element(&rt, "add/found").label.as_deref(), Some("Paper Crane#ORI, EUW, Lv. 120"));
        assert!(status(&rt).starts_with("Ready to save."));
        tap(&mut rt, "add/alias");
        type_text(&mut rt, "Main");
        save(&mut rt);

        assert!(!rt.state.add.open);
        let a = rt.state.accounts[0].clone();
        assert_eq!(
            (a.riot_id(), a.region.as_str(), a.alias.as_deref()),
            ("Paper Crane#ORI".into(), "EUW", Some("Main"))
        );
        assert_eq!((a.puuid.as_deref(), a.summoner_level), (Some(P1), Some(120)));
        assert!(a.last_switched_at.is_some(), "it's the account signed in now");
        assert_eq!(rt.state.sessions.load(&a.id).unwrap().unwrap().bytes(), sign_in(P1));
        assert!(element(&rt, &format!("switch/{}", a.id.0)).focused, "focus lands on the new card");
        assert!(shows(&rt, "Saved Paper Crane#ORI. Switch now signs in with one click."));
        assert_eq!(ProfileStore::at(&path).1.unwrap().len(), 1);

        tap(&mut rt, "add-account");
        probe(&mut rt);
        assert_eq!(status(&rt), "Already saved. Saving updates its sign-in and details.");
        assert!(shows(&rt, "Update account"));
        save(&mut rt);
        assert_eq!(rt.state.accounts.len(), 1, "saving again updates, never duplicates");
        assert_eq!(rt.state.accounts[0].alias.as_deref(), Some("Main"), "a blank nickname keeps the old one");
    }

    #[test]
    fn add_says_what_is_missing_and_never_saves_a_changed_sign_in() {
        let host = Arc::new(Host::default());
        let clients = Arc::new(Clients::default());
        let mut rt = app_live(&scratch("add-missing"), host.clone(), clients.clone(), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        tap(&mut rt, "add-account");

        probe(&mut rt);
        assert_eq!(status(&rt), "Waiting for a Riot Client sign-in.");
        clients.set(|l| signed_in_as(l, P1, "Paper Crane", "ORI"));
        probe(&mut rt);
        assert!(status(&rt).starts_with("Riot Client is signed in without \"Stay signed in\""));
        clients.set(|l| *l = crate::riot::live::Live::default());
        host.w().file = Some(sign_in(P1));
        probe(&mut rt);
        assert!(status(&rt).starts_with("Found a saved sign-in."));
        assert!(rt.find("add/save").is_none(), "nothing to save yet");

        clients.set(|l| signed_in_as(l, P1, "Paper Crane", "ORI"));
        probe(&mut rt);
        host.w().file = Some(sign_in(P2));
        save(&mut rt);
        assert_eq!(
            element(&rt, "add/error").text.as_deref(),
            Some("The signed-in account changed. Check the details, then save again.")
        );
        assert_eq!(rt.state.accounts.len(), 1, "nothing was saved");

        host.w().file = Some(sign_in(P1));
        clients.set(|l| signed_in_as(l, P1, "quiet ember", "mid"));
        probe(&mut rt);
        assert!(
            status(&rt).starts_with("Already saved.")
                && element(&rt, "add/found").label.unwrap().starts_with("quiet ember#mid"),
            "a profile without a PUUID matches by Riot ID"
        );
    }

    #[test]
    fn add_opens_a_clean_sign_in_for_another_account_after_asking() {
        let host = Arc::new(Host::with(|w| {
            w.file = Some(sign_in(STRANGER));
            w.running.insert("RiotClientServices".into());
        }));
        let clients = Arc::new(Clients::default());
        clients.set(|l| signed_in_as(l, STRANGER, "Velvet Hour", "DUO"));
        let mut rt = app_live(&scratch("add-clean"), host.clone(), clients.clone(), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        tap(&mut rt, "add-first");
        probe(&mut rt);

        tap(&mut rt, "add/sign-in");
        land_add(&mut rt);
        assert!(element(&rt, "add/ask").text.unwrap().starts_with("The account signed in now isn't saved"));
        assert!(rt.find("add/save").is_some(), "saving it first stays one click away");
        tap(&mut rt, "add/keep");
        assert_eq!(rt.state.add.opening, adding::Opening::Idle);
        assert!(host.w().calls.is_empty(), "nothing closed");

        tap(&mut rt, "add/sign-in");
        land_add(&mut rt);
        tap(&mut rt, "add/agree");
        land_add(&mut rt);
        assert_eq!(rt.state.add.opening, adding::Opening::Opened);
        assert_eq!(host.w().file, None, "the sign-in file is cleared, not signed out");
        assert!(host.w().killed.contains("RiotClientServices"));

        clients.set(|l| *l = crate::riot::live::Live::default());
        probe(&mut rt);
        assert!(status(&rt).starts_with("Riot Client is open on its sign-in screen."));
        clients.set(|l| signed_in_as(l, P2, "Northwind", "KR1"));
        host.w().file = Some(sign_in(P2));
        probe(&mut rt);
        save(&mut rt);
        assert_eq!(rt.state.accounts[0].riot_id(), "Northwind#KR1");
    }

    #[test]
    fn a_clean_sign_in_never_files_an_unknown_sign_in_under_the_last_used_profile() {
        let host = Arc::new(Host::with(|w| w.file = Some(sign_in(STRANGER))));
        let mut rt = app_live(&scratch("add-unowned"), host.clone(), Arc::new(Clients::default()), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        rt.update(|s, _| s.accounts[0].last_switched_at = Some(1));
        tap(&mut rt, "add-account");
        tap(&mut rt, "add/sign-in");
        land_add(&mut rt);
        assert!(matches!(rt.state.add.opening, adding::Opening::Ask(Ask::ReplaceUnsaved { .. })));
        assert!(!rt.state.has_sign_in(&AccountId(id)), "the profile without a PUUID didn't take it");
    }

    #[test]
    fn a_nickname_typed_for_one_account_is_dropped_when_another_signs_in() {
        let host = Arc::new(Host::with(|w| w.file = Some(sign_in(P1))));
        let clients = Arc::new(Clients::default());
        clients.set(|l| signed_in_as(l, P1, "Paper Crane", "ORI"));
        let mut rt = app_live(&scratch("add-alias"), host.clone(), clients.clone(), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        tap(&mut rt, "add-first");
        probe(&mut rt);
        tap(&mut rt, "add/alias");
        type_text(&mut rt, "Main");
        clients.set(|l| signed_in_as(l, P2, "Northwind", "KR1"));
        host.w().file = Some(sign_in(P2));
        probe(&mut rt);
        assert_eq!(rt.state.add.alias.text, "");
        save(&mut rt);
        assert_eq!(
            (rt.state.accounts[0].riot_id().as_str(), rt.state.accounts[0].alias.as_deref()),
            ("Northwind#KR1", None)
        );
    }

    #[test]
    fn the_signed_in_account_syncs_while_a_client_runs() {
        let path = scratch("auto-sync");
        let clients = Arc::new(Clients::default());
        let mut rt = app_live(&path, Arc::new(Host::default()), clients.clone(), None);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        let id = id_of(&rt, "Paper Crane#ORI");
        with_puuid(&mut rt, &id, P1);
        save_sign_in(&mut rt, &id, P1);
        assert_eq!(element(&rt, "details").label.as_deref(), Some("EUW"));

        clients.set(|l| l.snapshot = Some(snapshot(&P1.to_uppercase(), 120)));
        land(&mut rt);
        assert_eq!(element(&rt, "details").label.as_deref(), Some("EUW · Lv. 120"));
        assert!(rt.state.accounts[0].last_synced_at.is_some());

        drop(rt);
        let (_, loaded) = ProfileStore::at(&path);
        let saved = loaded.unwrap();
        assert_eq!((saved[0].summoner_level, saved[0].profile_icon_id), (Some(120), Some(29)), "the change is saved");
    }

    #[test]
    fn a_restored_sign_in_riot_client_turns_down_asks_for_a_new_one() {
        let host = Arc::new(Host::with(|w| {
            w.file = Some(sign_in(P1));
            w.running.insert("RiotClientServices".into());
        }));
        let clients = Arc::new(Clients::default());
        let mut rt = app_live(&scratch("rejected"), host.clone(), clients.clone(), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        with_puuid(&mut rt, &a, P1);
        save_sign_in(&mut rt, &b, P2);

        tap(&mut rt, &format!("switch/{b}"));
        land(&mut rt);
        assert!(rt.state.watch.is_some(), "the switch is watched even with auto-sync off");

        // Riot Client starts signed out and rewrites the file without a session.
        host.w().file = Some(b"riot-login:\n    persist: {}\n".to_vec());
        clients.set(|l| l.riot_client = Some(crate::riot::live::Login { signed_in: false, puuid: None }));
        let start = SystemTime::now();
        for i in 1..=2 {
            rt.set_wall_time(start + Duration::from_secs(3 * i));
            run_poll(&mut rt);
            while rt.state.probe_job.is_busy() {
                std::thread::sleep(Duration::from_millis(5));
                run_poll(&mut rt);
            }
        }
        settle(&mut rt);
        assert!(rt.state.watch.is_none());
        let b_now = rt.state.account(&AccountId(b.clone())).unwrap();
        assert!(b_now.sign_in_rejected);
        assert!(
            element(&rt, "list-notice")
                .text
                .unwrap()
                .starts_with("Riot Client didn't accept the saved sign-in for Quiet Ember#MID")
        );
        assert!(rt.find("sign-in-expired").is_some());
        assert_eq!(rt.state.switcher.target().map(|t| t.0.clone()), Some(b.clone()), "a sign-in opens for it");
        assert!(
            rt.state.sessions.load(&AccountId(b.clone())).unwrap().is_some(),
            "the old sign-in is kept until a new one"
        );

        rt.update(|s, _| _ = s.switcher.cancel());
        settle(&mut rt);
        assert!(shows(&rt, "Sign in"), "the card offers a new sign-in, not a switch");
    }

    #[test]
    fn a_probe_from_before_a_switch_says_nothing_about_it() {
        let mut rt = app_live(&scratch("stale-probe"), Arc::default(), Arc::new(Clients::default()), None);
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        let watch = |id: &str, puuid: &str, written| {
            let switched = riot::Switched { puuid: Some(puuid.into()), written };
            crate::syncing::Watch::new(AccountId(id.into()), &switched, 1)
        };
        let signed_in = |puuid: &str| {
            let mut live = crate::live::Live::default();
            signed_in_as(&mut live, puuid, "Paper Crane", "ORI");
            live
        };
        let now = SystemTime::now();
        rt.update(|s, _| {
            s.watch = Some(watch("b", P2, 7));
            let watched = Some((AccountId("a".into()), 5, 1));
            s.land_probe(crate::syncing::Probe { live: signed_in(P1), watched, ..Default::default() }, now);
            assert!(s.watch.is_some(), "the earlier account being signed in doesn't end the watch");
            s.land_probe(crate::syncing::Probe { live: signed_in(P1), ..Default::default() }, now);
            assert!(s.watch.is_some(), "nor does a probe from before any switch");
            let watched = Some((AccountId("b".into()), 7, 1));
            s.land_probe(crate::syncing::Probe { live: signed_in(P2), watched, ..Default::default() }, now);
            assert!(s.watch.is_none());
        });
    }

    #[test]
    fn no_profile_is_removed_while_a_step_may_still_save_its_sign_in() {
        let (open, gate) = mpsc::channel();
        let fake = Arc::new(Fake { gate: Some(gate).into(), ..Fake::installed() });
        let mut rt = app_at(&scratch("remove-busy"), fake, 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        save_sign_in(&mut rt, &a, P1);
        save_sign_in(&mut rt, &b, P2);
        tap(&mut rt, &format!("switch/{b}"));
        assert_eq!(step(&rt), Some(Step::Working));
        tap(&mut rt, &format!("remove/{a}"));
        tap(&mut rt, &format!("remove/{a}/yes"));
        assert_eq!(rt.state.accounts.len(), 2);
        assert!(element(&rt, "list-notice").text.unwrap().starts_with("A sign-in is being changed."));
        open.send(()).unwrap();
        open.send(()).unwrap();
        land(&mut rt);
        tap(&mut rt, &format!("remove/{a}/yes"));
        assert_eq!(rt.state.accounts.len(), 1);
        assert!(!rt.state.has_sign_in(&AccountId(a)));
    }

    #[test]
    fn without_a_data_folder_nothing_can_be_added() {
        let (profiles, loaded) = ProfileStore::unavailable();
        let services = Services { profiles, loaded, ..Services::offline() };
        let mut rt = runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0);
        assert_eq!(element(&rt, "load-error").role, "alert");
        assert!(rt.find("add-first").is_none());
        tap(&mut rt, "add-account");
        assert!(!rt.state.add.open);
    }

    use crate::tray::fake::Desk;
    use rune::{CloseResponse, TrayItem};

    /// A window with two saved accounts and a recorded tray.
    fn app_in_tray(name: &str, fake: Arc<Fake>) -> (Runtime<State>, Desk, String) {
        let mut rt = app_at(&scratch(name), fake, 860.0);
        add(&mut rt, "Paper Crane#ORI", "EUW", "Main");
        add(&mut rt, "Quiet Ember#MID", "KR", "");
        let id = id_of(&rt, "Quiet Ember#MID");
        save_sign_in(&mut rt, &id, P2);
        let desk = Desk::default();
        let shell = Box::new(desk.clone());
        rt.update(move |s, _| s.shell = Some(shell));
        run_poll(&mut rt);
        (rt, desk, id)
    }

    fn close(rt: &mut Runtime<State>) -> CloseResponse {
        let mut response = CloseResponse::Close;
        rt.update(|s, tx| response = s.close_requested(tx));
        response
    }

    #[test]
    fn the_tray_lists_accounts_and_switches_to_one() {
        let (mut rt, desk, id) = app_in_tray("tray-menu", Arc::new(Fake::installed()));
        run_poll(&mut rt);
        assert_eq!(desk.menus.lock().unwrap().len(), 1, "an unchanged menu isn't sent again");
        let labels = |menu: &crate::tray::Menu| -> Vec<(String, bool)> {
            let named = |i: &TrayItem| match i {
                TrayItem::Check { label, checked, .. } => Some((label.clone(), *checked)),
                _ => None,
            };
            menu.items.iter().filter_map(named).collect()
        };
        let mut shown = labels(&desk.menus.lock().unwrap()[0]);
        shown.sort();
        assert_eq!(shown, [("Main (EUW)".into(), false), ("Quiet Ember#MID (KR)".into(), false)]);

        open_menu(&mut rt);
        rt.update(|s, tx| s.tray_picked(&format!("switch/{id}"), tx));
        assert!(!rt.state.menu_open, "nothing covers the switch prompt");
        assert_eq!(*desk.calls.lock().unwrap(), ["open"], "the window opens in case there's a question");
        land(&mut rt);
        run_poll(&mut rt);
        let menu = desk.menus.lock().unwrap().last().unwrap().clone();
        assert_eq!(labels(&menu)[0], ("Quiet Ember#MID (KR)".into(), true), "the current account leads, checked");
        assert_eq!(menu.tooltip, "League Account Switcher: Quiet Ember#MID");

        rt.update(|s, tx| s.tray_picked("switch/gone", tx));
        assert!(rt.state.switcher.flow().is_none(), "an account removed since the menu opened starts nothing");
    }

    #[test]
    fn closing_hides_to_the_tray_only_when_asked_and_when_there_is_one() {
        let (mut rt, desk, _) = app_in_tray("tray-close", Arc::new(Fake::installed()));
        assert_eq!(close(&mut rt), CloseResponse::Close);
        assert!(desk.calls.lock().unwrap().is_empty());
        rt.update(|s, _| s.prefs.values.keep_in_tray = true);
        open_menu(&mut rt);
        assert_eq!(close(&mut rt), CloseResponse::Defer);
        assert!(!rt.state.menu_open);
        assert_eq!(*desk.calls.lock().unwrap(), ["hide"]);
        rt.update(|s, _| s.shell = None);
        assert_eq!(close(&mut rt), CloseResponse::Close, "no tray icon, no way back to a hidden window");
    }

    #[test]
    fn nothing_quits_the_app_while_a_sign_in_is_changing() {
        let (open, gate) = mpsc::channel();
        let fake = Arc::new(Fake { gate: Some(gate).into(), ..Fake::installed() });
        let (mut rt, desk, id) = app_in_tray("tray-busy", fake);
        tap(&mut rt, &format!("switch/{id}"));
        assert_eq!(step(&rt), Some(Step::Working));
        assert_eq!(close(&mut rt), CloseResponse::Defer);
        rt.update(|s, tx| s.tray_picked("exit", tx));
        assert_eq!(*desk.calls.lock().unwrap(), ["open"], "Exit shows why it didn't");
        settle(&mut rt);
        assert!(element(&rt, "list-notice").text.unwrap().starts_with("Wait for the sign-in change"));
        open.send(()).unwrap();
        open.send(()).unwrap();
        land(&mut rt);
        assert_eq!(close(&mut rt), CloseResponse::Close);
    }

    #[test]
    fn start_with_windows_shows_what_windows_says() {
        use crate::tray::fake::Registry;
        let startup = |blocked| Arc::new(Registry(StartupStatus::Off.into(), blocked));
        let open = |startup| {
            let services = Services { startup, ..Services::offline() };
            let mut rt = runtime_at(State::with(SystemTime::now(), TimeZone::system(), services), 860.0, 640.0);
            rt.update(|s, _| s.read_startup());
            land(&mut rt);
            open_menu(&mut rt);
            rt
        };
        let mut rt = open(startup(false));
        assert_eq!(rt.state.startup_status, StartupStatus::Off);
        for on in [StartupStatus::On, StartupStatus::Off] {
            tap(&mut rt, "start-with-windows");
            land(&mut rt);
            assert_eq!(rt.state.startup_status, on);
            assert!(rt.find("startup-problem").is_none());
        }
        let mut rt = open(startup(true));
        tap(&mut rt, "start-with-windows");
        land(&mut rt);
        assert!(element(&rt, "startup-problem/text").text.unwrap().contains("Task Manager"));
    }

    #[test]
    fn refresh_all_fills_in_from_the_running_client_and_the_windows_app() {
        let win = scratch("refresh-win").parent().unwrap().join("LeagueAccountSwitcher");
        std::fs::create_dir_all(&win).unwrap();
        std::fs::write(
            win.join("accounts.json"),
            format!(
                r#"[{{"Id":"0","Puuid":"{P1}","SummonerLevel":43,"ProfileIconId":3494,"HasRankData":true,
                    "RankedSolo":{{"Tier":"GOLD","Division":"II","LeaguePoints":40,"Wins":3,"Losses":2,"IsProvisional":false}},
                    "LastSyncedAt":"2026-12-16T16:02:35+00:00"}}]"#
            ),
        )
        .unwrap();
        let clients = Arc::new(Clients::default());
        let mut rt = app_live(&scratch("refresh"), Arc::new(Host::default()), clients.clone(), Some(win));
        rt.update(|s, _| s.prefs.values.auto_sync = false);
        add(&mut rt, "Paper Crane#ORI", "EUW", "");
        add(&mut rt, "Quiet Ember#MID", "EUW", "");
        let (a, b) = (id_of(&rt, "Paper Crane#ORI"), id_of(&rt, "Quiet Ember#MID"));
        with_puuid(&mut rt, &a, P1);
        with_puuid(&mut rt, &b, P2);
        clients.set(|l| l.snapshot = Some(snapshot(P2, 77)));

        tap(&mut rt, "refresh-all");
        land(&mut rt);
        let level = |rt: &Runtime<State>, id: &str| rt.state.account(&AccountId(id.into())).unwrap().summoner_level;
        assert_eq!((level(&rt, &a), level(&rt, &b)), (Some(43), Some(77)));
        assert_eq!(rt.state.account(&AccountId(a.clone())).unwrap().rank_text(), "Gold II 40 LP");
        assert_eq!(element(&rt, "list-notice").text.as_deref(), Some("Updated 2 of 2 accounts."));

        rt.update(|s, tx| {
            s.accounts.iter_mut().for_each(|x| x.last_synced_at = None);
            s.accounts.iter_mut().for_each(|x| x.summoner_level = None);
            s.fill_from_windows_app(tx.wall_time());
        });
        assert_eq!((level(&rt, &a), level(&rt, &b)), (Some(43), None), "launch fills in what the Windows app knows");

        clients.set(|l| l.snapshot = None);
        tap(&mut rt, "refresh-all");
        land(&mut rt);
        assert!(
            element(&rt, "list-notice").text.unwrap().starts_with("Nothing to update."),
            "the Windows app only fills accounts never synced here"
        );
    }

    #[test]
    fn save_failures_change_nothing_and_say_so() {
        let dir = scratch("blocked");
        let blocker = dir.parent().unwrap().join("not-a-dir");
        std::fs::write(&blocker, "file").unwrap();
        let host = Arc::new(Host::with(|w| w.file = Some(sign_in(P1))));
        let clients = Arc::new(Clients::default());
        clients.set(|l| signed_in_as(l, P1, "Paper Crane", "ORI"));
        let mut rt = app_live(&blocker.join(store::FILE), host, clients, None);
        tap(&mut rt, "add-first");
        probe(&mut rt);
        save(&mut rt);
        assert!(rt.state.accounts.is_empty());
        assert!(element(&rt, "add/error").text.unwrap().starts_with("Couldn't save your accounts"));

        rt.update(|s, _| {
            s.accounts = vec![
                profile::validate(
                    &profile::Draft { riot_id: "Paper Crane#ORI".into(), region: "EUW".into(), alias: String::new() },
                    &[],
                )
                .unwrap()
                .into_account(AccountId("p1".into()), 0),
            ];
            s.add = AddFlow::default();
            s.prefs.values.auto_sync = false;
            s.riot = Arc::new(Host::default());
        });
        tap(&mut rt, "switch/p1");
        land(&mut rt);
        rt.update(|s, _| s.riot = Arc::new(Host::with(|w| w.file = Some(sign_in(P1)))));
        tap(&mut rt, "switch/confirm");
        assert_eq!(rt.state.accounts[0].last_switched_at, None, "an unsaved confirmation isn't shown as one");
        assert!(!rt.state.has_sign_in(&AccountId("p1".into())), "the sign-in is rolled back with it");
        assert!(rt.state.switcher.confirmable().is_some(), "the switch stays open to retry");
        assert!(element(&rt, "switch/error").text.unwrap().starts_with("Couldn't save your accounts"));
    }

    #[test]
    fn an_unreadable_file_is_reported_and_left_alone() {
        let path = scratch("corrupt");
        std::fs::write(&path, "{ half a file").unwrap();
        let mut rt = app_at(&path, Arc::new(Fake::installed()), 860.0);
        assert_eq!(element(&rt, "load-error").role, "alert");
        assert!(element(&rt, "add-account").disabled);
        assert!(rt.find("add-first").is_none());
        tap(&mut rt, "add-account");
        assert!(!rt.state.add.open);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ half a file");
    }
}
