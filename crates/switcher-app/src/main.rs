//! Rune prototype of the account list and its settings page. It keeps saved profiles, their
//! encrypted Riot sign-ins and its own preferences apart from the Windows app's files, switches
//! Riot Client between saved sign-ins in one click, keeps an optional Riot API key in Windows
//! Credential Manager, posts notifications only after the person sets them up, and reaches
//! GitHub only when asked.

#![forbid(unsafe_code)]

mod adding;
mod alerts;
mod apikey;
mod clock;
mod controls;
mod flags;
mod flow;
mod glyphs;
mod icons;
mod launcher;
mod live;
mod paths;
mod prefs;
mod riot;
mod riotapi;
mod sessions;
mod settings;
mod store;
mod syncing;
mod theme;
mod tls;
mod typeface;
mod updates;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::tz::TimeZone;
use rune::credentials::Credentials;
use rune::{
    App, AppSpec, ColorScheme, Cx, El, Image, ImageCache, Latest, ScrollSpec, SecretInput, TextEdit, Titlebar, Tx, col,
    el, icon, row, text, text_input,
};
use rune_update::transport::{Transport, UreqTransport};
use switcher_core::list::{self, ListQuery, SortOrder};
use switcher_core::{
    Account, AccountId, Day, DecayBadge, Mode, Outcome, Switcher, Tier, decay_reminder, demo, profile,
};

use adding::AddFlow;
use alerts::{Notifier, NotifyStatus, Toast};
use apikey::{KeyOp, KeyStatus};
use controls::{Tone, button, chip, icon_button, icon_text_button, pill, segment, segmented, tag};
use flow::ListNotice;
use launcher::Launcher;
use paths::Client;
use prefs::{Pref, PrefStore};
use sessions::SessionStore;
use settings::Section;
use store::ProfileStore;
use theme::Theme;
use typeface::{APP_NAME, BADGE, BODY, CAPTION, DISPLAY, NAME, NUMERIC, RANK, SMALL};
use updates::UpdateResult;

const TITLEBAR_H: f32 = 38.0;
/// Below this window height the header and filters scroll with the list.
const COMPACT_H: f32 = 560.0;
/// Below this width a card moves its trash button up beside the name, so the rank and the switch
/// button still share a row.
const NARROW_W: f32 = 460.0;
const DECAY_WAKE: rune::WakeKey = rune::WakeKey::new(1);
const SYNC_WAKE: rune::WakeKey = rune::WakeKey::new(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Accounts,
    Settings,
}

/// Whether a path field's last save worked.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Notice {
    Saved,
    Error(String),
}

/// What the app talks to outside its window. Headless runs and tests get stand-ins that keep
/// nothing and reach nothing.
struct Services {
    prefs: PrefStore,
    credentials: Credentials,
    notifier: Box<dyn Notifier>,
    transport: Arc<dyn Transport>,
    profiles: ProfileStore,
    loaded: Result<Vec<Account>, String>,
    launcher: Arc<dyn Launcher>,
    sessions: Arc<SessionStore>,
    riot: Arc<dyn riot::Host>,
    /// The Windows app's data folder, to import its accounts and sign-ins from.
    windows_app: Option<std::path::PathBuf>,
    /// Riot Client and League Client, read for sync. `None` reads nothing.
    live: Option<Arc<dyn live::Source>>,
    /// Where `prefs.json` lives; the icon cache goes beside it.
    data_dir: Option<std::path::PathBuf>,
}

impl Services {
    fn for_process() -> Services {
        if rune::is_headless() {
            return Services::offline();
        }
        let file = rune::prefs::Prefs::open(prefs::APP_ID);
        let dir = file.path().and_then(std::path::Path::parent).map(std::path::Path::to_owned);
        let (profiles, loaded) = match &dir {
            Some(dir) => ProfileStore::at(dir.join(store::FILE)),
            None => (ProfileStore::memory(), Ok(Vec::new())),
        };
        let sessions = match &dir {
            Some(dir) => SessionStore::at(dir.join(sessions::DIR)),
            None => SessionStore::memory(),
        };
        Services {
            prefs: PrefStore::new(file),
            credentials: Credentials::system(),
            notifier: Box::new(alerts::System),
            transport: Arc::new(UreqTransport::new()),
            profiles,
            loaded,
            launcher: Arc::new(launcher::System),
            sessions: Arc::new(sessions),
            riot: Arc::new(riot::System::new()),
            windows_app: std::env::var_os("LOCALAPPDATA")
                .map(|d| std::path::PathBuf::from(d).join("LeagueAccountSwitcher"))
                .filter(|d| d.join("accounts.json").is_file()),
            live: Some(Arc::new(live::System::new())),
            data_dir: dir,
        }
    }

    fn offline() -> Services {
        Services {
            prefs: PrefStore::memory(),
            credentials: Credentials::memory(),
            notifier: Box::new(alerts::Offline),
            transport: Arc::new(updates::Unreachable),
            profiles: ProfileStore::memory(),
            loaded: Ok(Vec::new()),
            launcher: Arc::new(launcher::Offline),
            sessions: Arc::new(SessionStore::memory()),
            riot: Arc::new(riot::Offline),
            windows_app: None,
            live: None,
            data_dir: None,
        }
    }
}

struct State {
    zone: TimeZone,
    accounts: Vec<Account>,
    /// Demo accounts never raise a decay reminder.
    accounts_are_demo: bool,
    search: TextEdit,
    region: Option<String>,
    sort: SortOrder,
    page: Page,
    profiles: ProfileStore,
    /// Why saved profiles couldn't be read; saving stays off while it's set.
    load_error: Option<String>,
    add: AddFlow,
    /// Opening a clean Riot Client sign-in from the add panel.
    add_job: Latest<Result<(), riot::Stop>>,
    save_job: Latest<adding::Captured>,
    removing: Option<AccountId>,
    notice: Option<ListNotice>,
    launcher: Arc<dyn Launcher>,
    sessions: Arc<SessionStore>,
    riot: Arc<dyn riot::Host>,
    windows_app: Option<std::path::PathBuf>,
    switcher: Switcher,
    /// What the person agreed to for the open switch.
    consent: riot::Consent,
    switch_job: Latest<flow::JobResult>,
    /// An account whose Switch was pressed while another switch was open.
    busy_with: Option<AccountId>,
    switch_error: Option<String>,
    settings_section: Section,
    prefs: PrefStore,
    save_error: Option<String>,
    riot_path: TextEdit,
    league_path: TextEdit,
    riot_notice: Option<Notice>,
    league_notice: Option<Notice>,
    credentials: Credentials,
    api_key: SecretInput,
    key_status: KeyStatus,
    key_job: Latest<KeyStatus>,
    notifier: Box<dyn Notifier>,
    notify: NotifyStatus,
    test_notice: Option<Notice>,
    transport: Arc<dyn Transport>,
    update: UpdateResult,
    update_job: Latest<UpdateResult>,
    images: Option<ImageCache>,
    icon: Option<Image>,
    emblems: Vec<(Option<Tier>, Image)>,
    flags: Vec<(&'static str, Image)>,
    live: Option<Arc<dyn live::Source>>,
    data_dir: Option<std::path::PathBuf>,
    probe_job: Latest<syncing::Probe>,
    next_probe: Option<SystemTime>,
    /// When a sync last saved `accounts.json`, in Unix seconds.
    last_sync_save: i64,
    /// A restored sign-in Riot Client hasn't accepted yet.
    watch: Option<syncing::Watch>,
    refresh_job: Latest<syncing::Refreshed>,
    icon_job: Latest<Vec<(u32, Vec<u8>)>>,
    /// Profile icon ids asked for, loaded or not.
    icons_wanted: std::collections::BTreeSet<u32>,
    profile_icons: Vec<(u32, Image)>,
}

impl State {
    fn new() -> State {
        State::with(SystemTime::now(), TimeZone::system(), Services::for_process())
    }

    fn with(_now: SystemTime, zone: TimeZone, services: Services) -> State {
        let path = |p: &Option<String>| TextEdit::new(p.as_deref().unwrap_or(""));
        let values = &services.prefs.values;
        let (accounts, load_error) = match services.loaded {
            Ok(accounts) => (accounts, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        State {
            zone,
            accounts,
            accounts_are_demo: false,
            search: TextEdit::new(""),
            region: None,
            sort: SortOrder::LastUsed,
            page: Page::Accounts,
            profiles: services.profiles,
            load_error,
            add: AddFlow::default(),
            add_job: Latest::default(),
            save_job: Latest::default(),
            removing: None,
            notice: None,
            launcher: services.launcher,
            sessions: services.sessions,
            riot: services.riot,
            windows_app: services.windows_app,
            switcher: Switcher::default(),
            consent: riot::Consent::default(),
            switch_job: Latest::default(),
            busy_with: None,
            switch_error: None,
            settings_section: Section::Appearance,
            riot_path: path(&values.riot_client_path),
            league_path: path(&values.league_client_path),
            prefs: services.prefs,
            save_error: None,
            riot_notice: None,
            league_notice: None,
            credentials: services.credentials,
            api_key: SecretInput::empty().single_line(),
            key_status: KeyStatus::Checking,
            key_job: Latest::default(),
            notifier: services.notifier,
            notify: NotifyStatus::NotSetUp,
            test_notice: None,
            transport: services.transport,
            update: UpdateResult::new(updates::IDLE),
            update_job: Latest::default(),
            images: None,
            icon: None,
            emblems: Vec::new(),
            flags: Vec::new(),
            live: services.live,
            data_dir: services.data_dir,
            probe_job: Latest::default(),
            next_probe: None,
            last_sync_save: 0,
            watch: None,
            refresh_job: Latest::default(),
            icon_job: Latest::default(),
            icons_wanted: Default::default(),
            profile_icons: Vec::new(),
        }
    }

    /// Fictional accounts for scenes and tests. They are never saved.
    fn load_demo(&mut self) {
        self.load_demo_at(SystemTime::now());
    }

    fn load_demo_at(&mut self, now: SystemTime) {
        let (today, _) = clock::local_day(now, &self.zone);
        self.accounts = demo::accounts(today, flow::unix(now));
        self.accounts_are_demo = true;
    }

    fn query(&self) -> ListQuery {
        ListQuery { search: self.search.text.clone(), region: self.region.clone(), sort: self.sort }
    }

    fn emblem(&self, tier: Option<Tier>) -> Option<&Image> {
        self.emblems.iter().find(|(t, _)| *t == tier).map(|(_, image)| image)
    }

    fn flag(&self, region: &str) -> Option<&Image> {
        let file = flags::of(region)?;
        self.flags.iter().find(|(f, _)| *f == file).map(|(_, image)| image)
    }

    fn clear_filters(&mut self) {
        self.search = TextEdit::new("");
        self.region = None;
    }

    fn set_pref(&mut self, pref: Pref, change: impl FnOnce(&mut prefs::Preferences)) -> bool {
        let saved = self.prefs.update(pref, change);
        self.save_error = saved.as_ref().err().cloned();
        saved.is_ok()
    }

    fn set_theme(&mut self, scheme: ColorScheme, tx: &mut Tx) {
        if self.set_pref(Pref::Theme, |p| p.theme = scheme) {
            tx.set_color_scheme(scheme);
        }
    }

    fn save_path(&mut self, client: Client) {
        let (edit, pref) = match client {
            Client::Riot => (&self.riot_path, Pref::RiotClientPath),
            Client::League => (&self.league_path, Pref::LeagueClientPath),
        };
        let cleaned = paths::clean(&edit.text);
        let notice = match &cleaned {
            Some(raw) if paths::resolve(client, raw, paths::file_exists).is_none() => {
                Notice::Error(client.error().into())
            }
            _ => {
                let value = cleaned.clone();
                let saved = self.set_pref(pref, |p| match client {
                    Client::Riot => p.riot_client_path = value,
                    Client::League => p.league_client_path = value,
                });
                if saved { Notice::Saved } else { Notice::Error(self.save_error.take().unwrap_or_default()) }
            }
        };
        if notice == Notice::Saved {
            let shown = TextEdit::new(cleaned.as_deref().unwrap_or(""));
            match client {
                Client::Riot => self.riot_path = shown,
                Client::League => self.league_path = shown,
            }
        }
        match client {
            Client::Riot => self.riot_notice = Some(notice),
            Client::League => self.league_notice = Some(notice),
        }
    }

    fn set_up_notifications(&mut self) -> bool {
        self.notify = match self.notifier.set_up() {
            Ok(()) => NotifyStatus::Ready,
            Err(e) => NotifyStatus::Failed(e),
        };
        self.notify == NotifyStatus::Ready
    }

    fn set_decay_alerts(&mut self, on: bool) {
        if self.set_pref(Pref::DecayAlerts, |p| p.decay_alerts = on) && on {
            self.set_up_notifications();
        }
        self.test_notice = None;
    }

    fn send_test_notification(&mut self) {
        self.test_notice = Some(if !self.set_up_notifications() {
            Notice::Error("Couldn't set up Windows notifications.".into())
        } else if self.notifier.post(&Toast::test()) {
            Notice::Saved
        } else {
            Notice::Error("Windows didn't show the test notification.".into())
        });
    }

    /// Sends the day's grouped decay reminder when one is due. Only saved accounts count: the
    /// demo accounts here never do.
    fn check_decay(&mut self, now: SystemTime) -> bool {
        if !self.prefs.values.decay_alerts || self.accounts_are_demo {
            return false;
        }
        let (today, _) = clock::local_day(now, &self.zone);
        let unix = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let Some(reminder) = decay_reminder(&self.accounts, today, unix, self.prefs.values.last_decay_alert) else {
            return false;
        };
        if self.notify != NotifyStatus::Ready && !self.set_up_notifications() {
            return false;
        }
        self.notifier.post(&Toast::reminder(reminder.body))
            && self.set_pref(Pref::LastDecayAlert, |p| p.last_decay_alert = Some(unix))
    }

    fn read_key(&mut self) {
        let store = self.credentials.clone();
        self.key_status = KeyStatus::Checking;
        self.key_job.request(KeyOp::Read, move |op| apikey::run(&store, op));
    }

    fn save_key(&mut self) {
        if self.api_key.is_empty() {
            return;
        }
        let store = self.credentials.clone();
        self.key_status = KeyStatus::Checking;
        self.key_job.request(KeyOp::Save(self.api_key.take_secret()), move |op| apikey::run(&store, op));
    }

    fn remove_key(&mut self) {
        let store = self.credentials.clone();
        self.api_key.clear();
        self.key_status = KeyStatus::Checking;
        self.key_job.request(KeyOp::Remove, move |op| apikey::run(&store, op));
    }

    fn check_updates(&mut self) {
        if self.update_job.is_busy() {
            return;
        }
        let transport = self.transport.clone();
        self.update = UpdateResult::new(updates::CHECKING);
        self.update_job.request((), move |()| updates::check(&*transport, updates::build_commit()));
    }

    fn open_settings(&mut self) {
        self.page = Page::Settings;
    }

    fn show_section(&mut self, section: Section, tx: &mut Tx) {
        if self.settings_section != section {
            self.settings_section = section;
            tx.scroll_to_instant(settings::SCROLL, 0.0, 0.0);
        }
    }

    /// Back to the list as it was left, with focus on the button that opened settings. `ring`
    /// shows the focus ring, for a return by keyboard.
    fn close_settings(&mut self, tx: &mut Tx, ring: bool) {
        self.page = Page::Accounts;
        tx.focus("open-settings", ring);
    }
}

/// Lands background answers and sends a due decay reminder. True when anything changed.
fn poll(s: &mut State, _: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    if let Some(status) = s.key_job.take() {
        s.key_status = status;
        changed = true;
    }
    if let Some(result) = s.update_job.take() {
        s.update = result;
        changed = true;
    }
    if let Some((id, result)) = s.switch_job.take() {
        changed |= s.land_switch(&id, result, tx.wall_time());
    }
    if let Some(result) = s.add_job.take() {
        changed |= s.land_clean_sign_in(result);
    }
    if let Some(captured) = s.save_job.take() {
        changed |= s.land_saved(captured, tx.wall_time(), tx);
    }
    if let Some(probe) = s.probe_job.take() {
        changed |= s.land_probe(probe, tx.wall_time());
    }
    if let Some(refreshed) = s.refresh_job.take() {
        changed |= s.land_refresh(refreshed, tx.wall_time());
    }
    if let Some(icons) = s.icon_job.take() {
        changed |= s.land_icons(icons);
    }
    s.schedule_probe(tx.wall_time(), tx);
    if s.prefs.values.decay_alerts && !s.accounts_are_demo {
        let now = tx.wall_time();
        changed |= s.check_decay(now);
        tx.wake_at_wall_time_key(DECAY_WAKE, now + alerts::CHECK_EVERY);
    }
    changed
}

const ICON_PNG: &[u8] = include_bytes!("../../../src/LeagueAccountSwitcher/Assets/AppIcon.png");

const EMBLEM_PNGS: [(Option<Tier>, &[u8]); 11] = [
    (None, include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/unranked.png")),
    (Some(Tier::Iron), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/iron.png")),
    (Some(Tier::Bronze), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/bronze.png")),
    (Some(Tier::Silver), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/silver.png")),
    (Some(Tier::Gold), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/gold.png")),
    (Some(Tier::Platinum), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/platinum.png")),
    (Some(Tier::Emerald), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/emerald.png")),
    (Some(Tier::Diamond), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/diamond.png")),
    (Some(Tier::Master), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/master.png")),
    (Some(Tier::Grandmaster), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/grandmaster.png")),
    (Some(Tier::Challenger), include_bytes!("../../../src/LeagueAccountSwitcher/Assets/Ranks/challenger.png")),
];

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = &Theme::resolve(s.prefs.values.theme, cx.system_dark());
    let (today, tomorrow) = clock::local_day(cx.wall_time(), &s.zone);
    if let Some(at) = tomorrow {
        cx.wake_at_wall_time(at);
    }
    let settings_open = s.page == Page::Settings;
    let mut root = col()
        .key("root")
        .w_full()
        .h_full()
        .fill(t.bg)
        .child(titlebar(s, t, cx.chrome_insets()))
        .child(accounts_page(s, t, today, flow::unix(cx.wall_time()), cx.window_size()).hidden(settings_open));
    if settings_open {
        root = root.child(settings::page(s, t, cx.window_size().0));
    }
    root
}

fn titlebar(s: &State, t: &Theme, insets: rune::ChromeInsets) -> El {
    let mut icon = el().size(18.0, 18.0).radius(4.0).a11y_hidden();
    if let Some(image) = &s.icon {
        icon = icon.pixels(image.pixels());
    }
    let mut bar = row()
        .key("titlebar")
        .w_full()
        .h(TITLEBAR_H)
        .pl(insets.leading.max(12.0))
        .pr(insets.trailing.max(12.0))
        .gap(8.0)
        .items_center()
        .fill(t.titlebar)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.line)
        .window_drag()
        .child(icon)
        .child(text("League Account Switcher").font(APP_NAME).color(t.text_dim).truncate().shrink());
    if s.accounts_are_demo {
        bar = bar.child(
            tag("DEMO DATA", t).key("demo-tag").help("Every account shown is fictional and nothing here is saved."),
        );
    }
    bar
}

fn accounts_page(s: &State, t: &Theme, today: Day, now: i64, (width, height): (f32, f32)) -> El {
    let (compact, narrow) = (height < COMPACT_H, width < NARROW_W);
    let shown = list::apply(&s.accounts, &s.query());
    let mut rows = col().w_full().gap(10.0);
    if s.add.open {
        rows = rows.child(adding::add_panel(s, t, narrow));
    }
    rows = if s.accounts.is_empty() {
        if s.add.open { rows } else { rows.child(flow::empty_state(s, t)) }
    } else if shown.is_empty() {
        rows.child(no_matches(t))
    } else {
        shown.iter().fold(rows, |list, &i| list.child(account_card(s, t, &s.accounts[i], today, now, narrow)))
    };
    let mut top = vec![header(s, t)];
    if let Some(e) = &s.load_error {
        top.push(load_error(e, t));
    }
    if !s.accounts.is_empty() {
        top.push(toolbar(s, t));
    }
    top.extend(flow::notice(s, t));
    let rows = rows.key("account-rows").role("list").label("Accounts").px(20.0).pb(16.0);
    let scroll = col().key("accounts").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec { stick_bottom: false });
    // A short window scrolls the header and filters with the list, so the cards keep some room.
    let mut page = col().key("accounts-page").w_full().grow(1.0).min_h(0.0);
    page = if compact {
        page.child(top.into_iter().fold(scroll, El::child).child(rows))
    } else {
        top.into_iter().fold(page, El::child).child(scroll.child(rows))
    };
    if let Some(panel) = flow::switch_panel(s, t) {
        page = page.child(panel);
    }
    let page = match footer(s, t, &shown, now) {
        Some(footer) if !s.accounts.is_empty() => page.child(footer),
        _ => page,
    };
    if s.removing.is_some() || s.add.open || s.switcher.flow().is_some() {
        page.on_escape(State::escape_list)
    } else {
        page
    }
}

fn load_error(message: &str, t: &Theme) -> El {
    row()
        .key("load-error")
        .role("alert")
        .mx(20.0)
        .mb(12.0)
        .px(14.0)
        .py(10.0)
        .radius(10.0)
        .fill(t.severity(switcher_core::Severity::Urgent).0)
        .child(text(message).font(BODY).color(t.error).wrap())
}

fn header(s: &State, t: &Theme) -> El {
    let caption = if s.accounts_are_demo {
        "Fictional demo accounts. Nothing here is saved."
    } else {
        "Sign in once, then switch accounts in one click."
    };
    let titles = col().gap(2.0).grow(1.0).shrink().child(text("Accounts").font(DISPLAY).color(t.text));
    // The caption explains an empty list; a full one speaks for itself.
    let titles = if !s.accounts.is_empty() {
        titles
    } else {
        titles.child(text(caption).font(CAPTION).color(t.text_dim).wrap())
    };
    let can_add = !s.profiles.is_blocked() && !s.add.open;
    let add = icon_text_button("add-account", &glyphs::PLUS, "Add account", Tone::Primary, can_add, t);
    let add = if can_add { add.on_press(State::open_add) } else { add };
    let refreshing = s.refresh_job.is_busy();
    let can_refresh = !s.accounts.is_empty() && !s.accounts_are_demo && !refreshing;
    let refresh_label = match (refreshing, s.key_status == KeyStatus::Saved) {
        (true, _) => "Refreshing accounts…",
        (false, true) => "Refresh all accounts",
        (false, false) => "Refresh accounts",
    };
    let refresh = icon_button(
        "refresh-all",
        if refreshing { &glyphs::LOADER } else { &glyphs::REFRESH },
        refresh_label,
        can_refresh,
        t,
    );
    let refresh = if can_refresh {
        refresh.on_press(|s: &mut State, tx: &mut Tx| s.refresh_all(tx.wall_time()))
    } else {
        refresh
    };
    let settings =
        icon_button("open-settings", &glyphs::SETTINGS, "Settings", true, t).on_press(|s: &mut State, tx: &mut Tx| {
            s.open_settings();
            tx.focus(s.settings_section.nav_key(), false);
        });
    // An empty list has its own Add account button, and nothing to refresh.
    let listed = !s.accounts.is_empty();
    let mut actions = row().gap(4.0).items_center();
    if listed {
        actions = actions.child(refresh);
    }
    actions = actions.child(settings);
    if listed || s.profiles.is_blocked() {
        actions = actions.child(el().w(4.0)).child(add);
    }
    row().w_full().px(20.0).pt(14.0).pb(10.0).gap(12.0).flex_wrap().items_center().child(titles).child(actions)
}

fn toolbar(s: &State, t: &Theme) -> El {
    let search = controls::field(text_input(&s.search, BODY), t)
        .key("search")
        .label("Search accounts")
        .placeholder("Search Riot ID, nickname or region", t.text_dim)
        .w_full()
        .on_edit(|s: &mut State| &mut s.search);

    let region_chip = |label: String, value: Option<String>| {
        let on = s.region == value;
        chip(
            format!("region/{}", value.as_deref().unwrap_or("all")),
            label,
            on,
            value.as_deref().and_then(|v| s.flag(v)),
            t,
        )
        .on_press(move |s: &mut State| s.region = value.clone())
    };
    let options = list::region_options(&s.accounts);
    let regions = (options.len() > 1).then(|| {
        options.into_iter().fold(
            row()
                .key("regions")
                .role("radiogroup")
                .label("Region")
                .gap(6.0)
                .flex_wrap()
                .child(region_chip("All regions".into(), None)),
            |r, code| r.child(region_chip(code.clone(), Some(code))),
        )
    });

    let sorts = SortOrder::ALL.into_iter().fold(segmented("sort", "Sort by", t), |r, order| {
        r.child(
            segment(format!("sort/{}", order.label()), order.label(), s.sort == order, t)
                .on_press(move |s: &mut State| s.sort = order),
        )
    });
    let mut filters = row().w_full().gap(10.0).flex_wrap().items_center().justify_between();
    if let Some(regions) = regions {
        filters = filters.child(regions.shrink());
    }
    col().w_full().px(20.0).pb(14.0).gap(10.0).child(search).child(filters.child(sorts))
}

fn account_card(s: &State, t: &Theme, a: &Account, today: Day, now: i64, narrow: bool) -> El {
    let target = s.switcher.target() == Some(&a.id);
    let id = a.id.clone();

    let mut avatar = el().size(44.0, 44.0).radius(22.0).center().fill(t.field).a11y_hidden();
    avatar = match s.profile_icon(a.profile_icon_id) {
        Some(image) => avatar.pixels(image.pixels()),
        None => avatar.child(text(a.initial().unwrap_or_else(|| "?".into())).font(NAME).color(t.text_dim)),
    };

    let mut name = row().gap(1.0).items_center().child(text(a.title()).font(NAME).color(t.text).truncate());
    if let Some(tag) = a.tag() {
        name = name.child(text(tag).font(BODY).color(t.text_dim));
    }
    let signed_in = s.has_sign_in(&a.id);
    let restorable = s.can_restore(&a.id);
    // One quiet line: the Riot ID under a nickname, the region and the level. Only the Riot ID
    // truncates, so the region always shows.
    let region = a.region_code();
    let facts: Vec<String> = [region.clone(), a.summoner_level.filter(|l| *l > 0).map(|l| format!("Lv. {l}"))]
        .into_iter()
        .flatten()
        .collect();
    let mut lines = col().gap(4.0).grow(1.0).shrink().min_w(0.0).child(name);
    let mut details = row().key("details").min_w(0.0);
    let mut spoken: Vec<String> = Vec::new();
    if let Some(sub) = a.subtitle() {
        let sep = if facts.is_empty() { "" } else { " · " };
        details = details.child(text(format!("{sub}{sep}")).font(SMALL).color(t.text_dim).truncate().shrink());
        spoken.push(sub);
    }
    if let Some(image) = region.as_deref().and_then(|r| s.flag(r)) {
        details = details.child(controls::flag(image).mr(5.0));
    }
    if !facts.is_empty() {
        details = details.child(text(facts.join(" · ")).font(SMALL).color(t.text_dim));
        spoken.extend(facts.iter().cloned());
    }
    if !spoken.is_empty() {
        lines = lines.child(details.label(spoken.join(" · ")));
    }
    if signed_in && a.sign_in_rejected {
        lines = lines.child(
            row()
                .key("sign-in-expired")
                .gap(5.0)
                .items_center()
                .label("Saved sign-in is no longer valid. Sign in again.")
                .child(icon(&glyphs::ALERT, 14.0).color(t.text).a11y_hidden())
                .child(text("Sign in again").font(SMALL).color(t.text).a11y_hidden()),
        );
    }
    let mut identity = row().gap(12.0).items_center().grow(1.0).flex_basis(200.0).shrink().child(avatar).child(lines);
    if let Some(at) = a.last_synced_at {
        identity = identity.help(format!("Synced {}", profile::ago(now, at)));
    }

    let rank = &a.ranked_solo;
    let tier = if a.has_rank() { rank.tier } else { None };
    let decay = DecayBadge::for_rank(rank, today);
    let rank_ink = if a.has_rank() { t.rank_text(tier, s.prefs.values.colored_rank_text) } else { t.text_dim };
    let rank_font = if a.has_rank() { RANK } else { BODY };
    let record = a.record_text();
    let rank_text = if a.has_rank() || a.last_synced_at.is_some() { a.rank_text() } else { "Never synced".into() };
    let said = if record.is_empty() { rank_text.clone() } else { format!("{rank_text}, {record}") };
    let mut rank_line = text(rank_text).key("rank").font(rank_font).color(rank_ink).label(format!("Solo/Duo: {said}"));
    if !record.is_empty() {
        rank_line = rank_line.help(format!("Solo/Duo: {record}"));
    }
    let mut standing = col().gap(4.0).child(rank_line);
    if decay.is_visible() {
        standing = standing.child(row().child(decay_badge(decay, t)));
    }
    let mut emblem = el().size(40.0, 40.0).a11y_hidden();
    if a.has_rank()
        && let Some(image) = s.emblem(tier)
    {
        emblem = emblem.pixels(image.pixels());
    }
    // A fixed column lines ranks up across cards; it never truncates a rank.
    let ranked = row().gap(10.0).items_center().child(emblem).child(standing);
    // A fixed column lines ranks up across wide cards; it never truncates a rank.
    let ranked = if narrow { ranked.grow(1.0) } else { ranked.w(220.0) };

    let switch_label = match (target, restorable) {
        (true, _) => "Switching…",
        (false, true) => "Switch",
        (false, false) => "Sign in",
    };
    let switch = button(
        format!("switch/{}", a.id.0),
        switch_label,
        if target { Tone::Primary } else { Tone::Secondary },
        true,
        t,
    )
    .label(match (target, restorable) {
        (true, _) => format!("Switching to {}", a.title()),
        (false, true) => format!("Switch to {}", a.title()),
        (false, false) => format!("Sign in to {} and save it", a.title()),
    })
    .w(if narrow { 88.0 } else { 104.0 })
    .on_press(move |s: &mut State, tx: &mut Tx| s.start_switch(&id, tx));
    let rid = a.id.clone();
    let busy = target && s.switcher.is_working();
    let remove = icon_button(
        format!("remove/{}", a.id.0),
        &glyphs::TRASH,
        &format!("Remove {} from this PC", a.riot_id()),
        !busy,
        t,
    );
    let remove = if busy { remove } else { remove.on_press(move |s: &mut State, tx: &mut Tx| s.ask_remove(&rid, tx)) };

    let card = row()
        .key(format!("account/{}", a.id.0))
        .role("listitem")
        .label(card_name(a, now))
        .a11y_selected(target)
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(14.0)
        .flex_wrap()
        .items_center()
        .radius(12.0)
        .fill(if target { t.surface_selected } else { t.surface })
        .border(1.0, if target { t.accent } else { t.line });
    if s.removing.as_ref() == Some(&a.id) {
        card.child(identity).child(flow::remove_strip(a, signed_in, t))
    } else if narrow {
        card.child(identity.w_full().child(remove))
            .child(row().w_full().gap(14.0).items_center().child(ranked).child(switch))
    } else {
        card.child(identity).child(
            // If even the wide layout runs short, the actions wrap under the rank.
            row()
                .gap(14.0)
                .flex_wrap()
                .items_center()
                .shrink()
                .min_w(0.0)
                .child(ranked)
                .child(row().gap(8.0).child(switch).child(remove)),
        )
    }
}

/// What a screen reader hears for a card: who it is, where, and how fresh its details are.
fn card_name(a: &Account, now: i64) -> String {
    let mut parts: Vec<String> = a.subtitle().is_some().then(|| a.title()).into_iter().collect();
    parts.push(a.riot_id());
    parts.extend(a.region_code());
    parts.push(match a.last_synced_at {
        Some(at) => format!("synced {}", profile::ago(now, at)),
        None => "never synced".into(),
    });
    parts.join(", ")
}

fn decay_badge(badge: DecayBadge, t: &Theme) -> El {
    let (bg, fg) = t.severity(badge.severity());
    let (label, hint) = (badge.label(), badge.hint());
    let spoken = format!("{label}. {hint}");
    pill(label, BADGE, bg, fg).key("decay").help(hint).label(spoken)
}

fn no_matches(t: &Theme) -> El {
    col()
        .key("no-matches")
        .w_full()
        .py(40.0)
        .gap(12.0)
        .items_center()
        .child(text("No accounts match these filters.").font(BODY).color(t.text_dim))
        .child(button("clear-filters", "Clear filters", Tone::Secondary, true, t).on_press(State::clear_filters))
}

/// The account last switched to here, and how many a filter hides. Riot Client may have been
/// signed in elsewhere since. None when there is nothing to say.
fn footer(s: &State, t: &Theme, shown: &[usize], now: i64) -> Option<El> {
    let filtered = shown.len() != s.accounts.len();
    let last = profile::last_confirmed(&s.accounts);
    let status = match last {
        Some(a) => {
            format!("Last switched to {} · {}", a.riot_id(), profile::ago(now, a.last_switched_at.unwrap_or(now)))
        }
        None if filtered => String::new(),
        None => return None,
    };
    let row =
        row()
            .key("footer")
            .w_full()
            .px(20.0)
            .py(10.0)
            .gap(12.0)
            .items_center()
            .fill(t.surface)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.line)
            .child(
                text(status).key("last-confirmed").font(SMALL).color(t.text_dim).truncate().shrink().help(
                    "The account this app last switched to. Riot Client may be signed in to another account since.",
                ),
            )
            .child(el().grow(1.0))
            .child(
                text(if filtered { list::count_text(shown.len(), s.accounts.len()) } else { String::new() })
                    .key("count")
                    .font(NUMERIC)
                    .color(t.text_dim),
            );
    Some(row)
}

fn first_ranked(s: &State) -> AccountId {
    let first = list::apply(&s.accounts, &ListQuery { sort: SortOrder::Rank, ..ListQuery::default() })[0];
    s.accounts[first].id.clone()
}

/// A demo switch at a given step, without starting anything.
fn demo_switch(s: &mut State, outcome: Option<Outcome>) {
    let id = first_ranked(s);
    s.switcher.begin(&id, Mode::Restore);
    if let Some(outcome) = outcome {
        s.switcher.settle(&id, outcome);
    }
}

/// Three fictional saved profiles, as a person might have added them.
fn sample_profiles(s: &mut State) {
    let now = flow::unix(SystemTime::now());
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

/// The add panel over a fictional sign-in: found when `signed_in`, already saved when `known`.
fn add_scene(s: &mut State, name: &str, signed_in: bool, known: bool) {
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

type Scene = (&'static str, fn(&mut State));

const SCENES: &[Scene] = &[
    ("default", State::load_demo),
    ("empty", |_| {}),
    ("profiles", sample_profiles),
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
    ("load-error", |s| {
        s.load_error = Some(
            r"C:\Users\you\AppData\Roaming\LeagueAccountSwitcher.RunePrototype\accounts.json isn't a saved-accounts file this version can read. Saving is off so the file isn't overwritten."
                .into(),
        );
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
    ("settings", |s| {
        s.load_demo();
        s.region = Some("EUW".into());
        s.open_settings();
    }),
    ("settings-clients", |s| {
        s.open_settings();
        s.settings_section = Section::Clients;
        s.prefs.update(Pref::LaunchTarget, |p| p.launch_target = prefs::LaunchTarget::RiotClient).ok();
        s.riot_path = TextEdit::new(r"D:\Games\Riot Client");
        s.riot_notice = Some(Notice::Error(paths::RIOT_PATH_ERROR.into()));
        s.league_notice = Some(Notice::Saved);
    }),
    ("settings-alerts", |s| {
        s.open_settings();
        s.settings_section = Section::Alerts;
        s.prefs.update(Pref::DecayAlerts, |p| p.decay_alerts = true).ok();
        s.notify = NotifyStatus::Ready;
        s.test_notice = Some(Notice::Saved);
    }),
    ("settings-api", |s| {
        s.open_settings();
        s.settings_section = Section::RiotApi;
        s.key_status = KeyStatus::Saved;
    }),
    ("settings-about", |s| {
        s.open_settings();
        s.settings_section = Section::About;
        s.update = UpdateResult {
            message: "Update available: v2.4.0 (1a2b3c4d).".into(),
            release_page: Some("https://github.com/lovelyheat/league-account-switcher/releases/tag/v2.4.0".into()),
            download: Some(
                "https://github.com/lovelyheat/league-account-switcher/releases/download/v2.4.0/LeagueAccountSwitcher-win-x64.zip"
                    .into(),
            ),
        };
    }),
    ("settings-errors", |s| {
        s.open_settings();
        s.settings_section = Section::Alerts;
        s.save_error = Some("Couldn't save the theme: access is denied.".into());
        s.key_status = KeyStatus::Failed("Couldn't save the key: the store stayed locked.".into());
        s.notify = NotifyStatus::Failed("Windows notifications aren't available here.".into());
        s.update = UpdateResult::new("Couldn't reach GitHub. Check your connection and try again.");
    }),
];

fn setup(s: &mut State, waker: rune::Waker) {
    s.key_job.set_waker(waker.clone());
    s.update_job.set_waker(waker.clone());
    s.switch_job.set_waker(waker.clone());
    s.add_job.set_waker(waker.clone());
    s.save_job.set_waker(waker.clone());
    s.probe_job.set_waker(waker.clone());
    s.refresh_job.set_waker(waker.clone());
    s.icon_job.set_waker(waker.clone());
    s.read_key();
    let cache = s.images.insert(ImageCache::new(waker));
    s.icon = Some(cache.load(ICON_PNG));
    s.emblems = EMBLEM_PNGS.iter().map(|&(tier, png)| (tier, cache.load(png))).collect();
    s.flags = flags::PNGS.iter().map(|&(file, png)| (file, cache.load(png))).collect();
    s.fill_from_windows_app(SystemTime::now());
    s.request_icons();
}

fn spec() -> AppSpec<State> {
    AppSpec {
        scenes: SCENES,
        fonts: &[typeface::FONT],
        families: (typeface::FAMILY, "ui-monospace"),
        setup: Some(setup),
        poll: Some(poll),
        min_size: Some((380.0, 360.0)),
        ..AppSpec::new("League Account Switcher (Rune prototype)", (860.0, 660.0), State::new, view)
    }
}

fn main() {
    let state = State::new();
    let scheme = state.prefs.values.theme;
    App::new_with(spec(), move || state).titlebar(Titlebar::new(TITLEBAR_H)).color_scheme(scheme).run();
}

#[cfg(test)]
mod tests;
