//! League Account Switcher: the account list and its settings. It keeps saved profiles, their
//! encrypted Riot sign-ins and its own preferences apart from the earlier Windows app's files, switches
//! Riot Client between saved sign-ins in one click, keeps an optional Riot API key in Windows
//! Credential Manager, posts notifications only after the person sets them up, and reaches
//! GitHub only when asked.

#![forbid(unsafe_code)]
// Debug builds keep a console for logs and headless output.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod adding;
mod alerts;
mod clock;
mod data;
mod renaming;
mod riot;
mod scenes;
mod settings;
mod switching;
mod syncing;
mod tray;
mod ui;
mod updates;

use data::{apikey, migrate, prefs, sessions, store};
use riot::{launcher, live, paths};
use ui::{controls, flags, glyphs, theme, typeface};

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use jiff::tz::TimeZone;
use rune::credentials::Credentials;
use rune::{
    App, AppSpec, ColorScheme, Cx, El, Image, ImageCache, Latest, ScrollSpec, SecretInput, TextEdit, Titlebar, Tx, col,
    el, icon, row, text, text_input,
};
use rune_update::transport::{Transport, UreqTransport};
use scenes::SCENES;
#[cfg(test)]
use scenes::sample_profiles;
use switcher_core::list::{self, ListQuery, SortOrder};
use switcher_core::{
    Account, AccountId, Day, DecayBadge, Mode, Outcome, Switcher, Tier, decay_reminder, demo, profile,
};

use accounts::accounts_page;
use adding::AddFlow;
use alerts::{Notifier, NotifyStatus, Toast};
use apikey::{KeyOp, KeyStatus};
use controls::{Tone, button, chip, icon_button, icon_text_button, pill, segment, segmented, tag};
use launcher::Launcher;
use paths::Client;
use prefs::{Pref, PrefStore};
use sessions::SessionStore;
use store::ProfileStore;
use switching::ListNotice;
use theme::Theme;
use tray::StartupStatus;
use typeface::{APP_NAME, BADGE, BODY, CAPTION, DISPLAY, NAME, NUMERIC, RANK, SMALL};
use updates::UpdateResult;

const TITLEBAR_H: f32 = 38.0;
/// Below this window height the header and filters scroll with the list.
const COMPACT_H: f32 = 560.0;
/// Below this width a card moves its edit and remove buttons up beside the name, so the rank and the switch
/// button still share a row.
const NARROW_W: f32 = 700.0;
const DECAY_WAKE: rune::WakeKey = rune::WakeKey::new(1);
const SYNC_WAKE: rune::WakeKey = rune::WakeKey::new(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Accounts,
    Advanced,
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
    startup: Arc<dyn tray::Startup>,
    /// Where `prefs.json` lives; the icon cache goes beside it.
    data_dir: Option<std::path::PathBuf>,
}

impl Services {
    fn for_process() -> Services {
        if rune::is_headless() {
            return Services::offline();
        }
        let folder = |id| rune::prefs::Prefs::open(id).path()?.parent().map(std::path::Path::to_owned);
        let dir = folder(prefs::OLD_APP_ID).zip(folder(prefs::APP_ID)).map(|(old, new)| migrate::data_dir(&old, &new));
        let file = match &dir {
            Some(dir) => rune::prefs::Prefs::at(dir.join(prefs::FILE)),
            None => rune::prefs::Prefs::memory(),
        };
        let (profiles, loaded) = match &dir {
            Some(dir) => ProfileStore::at(dir.join(store::FILE)),
            None => ProfileStore::unavailable(),
        };
        let sessions = match &dir {
            Some(dir) => SessionStore::at(dir.join(sessions::DIR)),
            None => SessionStore::memory(),
        };
        let riot = riot::System::new();
        if let Some(dir) = &dir {
            store::clear_unfinished(dir, None);
        }
        sessions.clear_unfinished();
        riot.clear_unfinished();
        Services {
            prefs: PrefStore::new(file),
            credentials: Credentials::system(),
            notifier: Box::new(alerts::System),
            transport: Arc::new(UreqTransport::new()),
            profiles,
            loaded,
            launcher: Arc::new(launcher::System),
            sessions: Arc::new(sessions),
            riot: Arc::new(riot),
            windows_app: std::env::var_os("LOCALAPPDATA")
                .map(|d| std::path::PathBuf::from(d).join("LeagueAccountSwitcher"))
                .filter(|d| d.join("accounts.json").is_file()),
            live: Some(Arc::new(live::System::new())),
            startup: Arc::new(tray::RunKey),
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
            startup: Arc::new(tray::NoStartup),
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
    renaming: Option<renaming::Rename>,
    notice: Option<ListNotice>,
    launcher: Arc<dyn Launcher>,
    sessions: Arc<SessionStore>,
    riot: Arc<dyn riot::Host>,
    windows_app: Option<std::path::PathBuf>,
    switcher: Switcher,
    /// What the person agreed to for the open switch.
    consent: riot::Consent,
    switch_job: Latest<switching::JobResult>,
    /// An account whose Switch was pressed while another switch was open.
    busy_with: Option<AccountId>,
    switch_error: Option<String>,
    menu_open: bool,
    /// Counts openings of Advanced, so a file picked for an earlier one is ignored.
    advanced_visit: u32,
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
    startup: Arc<dyn tray::Startup>,
    startup_status: StartupStatus,
    startup_job: Latest<StartupStatus>,
    /// The window and tray icon. `None` when the tray couldn't be set up, and in headless runs.
    shell: Option<Box<dyn tray::Shell>>,
    tray_shown: Option<tray::Menu>,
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
            renaming: None,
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
            menu_open: false,
            advanced_visit: 0,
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
            startup: services.startup,
            startup_status: StartupStatus::Checking,
            startup_job: Latest::default(),
            shell: None,
            tray_shown: None,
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
        self.accounts = demo::accounts(today, switching::unix(now));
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
        self.path_notice(client, notice);
    }

    fn path_notice(&mut self, client: Client, notice: Notice) {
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

    /// Back to the list as it was left, with focus on the button that opened settings. `ring`
    /// shows the focus ring, for a return by keyboard.
    fn close_settings(&mut self, tx: &mut Tx, ring: bool) {
        self.show_accounts();
        tx.focus(settings::GEAR, ring);
    }

    fn show_accounts(&mut self) {
        self.menu_open = false;
        self.page = Page::Accounts;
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
    if let Some(status) = s.startup_job.take() {
        s.startup_status = status;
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
    s.sync_tray();
    if s.prefs.values.decay_alerts && !s.accounts_are_demo {
        let now = tx.wall_time();
        changed |= s.check_decay(now);
        tx.wake_at_wall_time_key(DECAY_WAKE, now + alerts::CHECK_EVERY);
    }
    changed
}

/// The id `build.rs` embeds the exe's icon under. Windows shows it on the taskbar, in its
/// previews and in Alt+Tab.
#[cfg(target_os = "windows")]
const ICON_RESOURCE: u16 = 1;

const ICON_PNG: &[u8] = include_bytes!("../assets/app-icon.png");

const EMBLEM_PNGS: [(Option<Tier>, &[u8]); 11] = [
    (None, include_bytes!("../assets/ranks/unranked.png")),
    (Some(Tier::Iron), include_bytes!("../assets/ranks/iron.png")),
    (Some(Tier::Bronze), include_bytes!("../assets/ranks/bronze.png")),
    (Some(Tier::Silver), include_bytes!("../assets/ranks/silver.png")),
    (Some(Tier::Gold), include_bytes!("../assets/ranks/gold.png")),
    (Some(Tier::Platinum), include_bytes!("../assets/ranks/platinum.png")),
    (Some(Tier::Emerald), include_bytes!("../assets/ranks/emerald.png")),
    (Some(Tier::Diamond), include_bytes!("../assets/ranks/diamond.png")),
    (Some(Tier::Master), include_bytes!("../assets/ranks/master.png")),
    (Some(Tier::Grandmaster), include_bytes!("../assets/ranks/grandmaster.png")),
    (Some(Tier::Challenger), include_bytes!("../assets/ranks/challenger.png")),
];

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let t = &Theme::resolve(s.prefs.values.theme, cx.system_dark());
    let (today, tomorrow) = clock::local_day(cx.wall_time(), &s.zone);
    if let Some(at) = tomorrow {
        cx.wake_at_wall_time(at);
    }
    let advanced = s.page == Page::Advanced;
    let mut root = col().key("root").w_full().h_full().fill(t.bg).child(titlebar(s, t, cx.chrome_insets())).child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .items_center()
            .hidden(advanced)
            .child(accounts_page(s, t, today, switching::unix(cx.wall_time()), cx.window_size()).max_w(1080.0)),
    );
    if advanced {
        root = root.child(settings::advanced(s, t));
    } else if s.menu_open {
        root = root.child(settings::menu(s, t));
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
        .modal_exempt(true)
        .child(icon)
        .child(text(alerts::APP_NAME).font(APP_NAME).color(t.text_dim).truncate().shrink());
    if s.accounts_are_demo {
        bar = bar.child(
            tag("DEMO DATA", t).key("demo-tag").help("Every account shown is fictional and nothing here is saved."),
        );
    }
    bar
}

fn setup(s: &mut State, waker: rune::Waker) {
    s.key_job.set_waker(waker.clone());
    s.update_job.set_waker(waker.clone());
    s.startup_job.set_waker(waker.clone());
    s.switch_job.set_waker(waker.clone());
    s.add_job.set_waker(waker.clone());
    s.save_job.set_waker(waker.clone());
    s.probe_job.set_waker(waker.clone());
    s.refresh_job.set_waker(waker.clone());
    s.icon_job.set_waker(waker.clone());
    s.read_key();
    s.read_startup();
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
        ..AppSpec::new(alerts::APP_NAME, (860.0, 660.0), State::new, view)
    }
}

fn main() {
    // Two copies would overwrite each other's account list and fight over Riot's sign-in file.
    // This comes before any data is moved or read. A second launch brings the first forward.
    if !rune::is_headless() && !rune::single_instance(prefs::APP_ID) {
        return;
    }
    #[cfg(target_os = "windows")]
    rune::set_app_icon_resource(ICON_RESOURCE);
    let state = State::new();
    let scheme = state.prefs.values.theme;
    let mut app = App::new_with(spec(), move || state)
        .titlebar(Titlebar::new(TITLEBAR_H))
        .color_scheme(scheme)
        .on_close_request(State::close_requested);
    if !rune::is_headless() {
        // Without a tray icon there would be no way back to a hidden window, so the app then
        // always shows one, and closing it quits.
        match tray::System::new(app.handle()) {
            Ok(shell) => {
                app.handle().update(move |s, _| s.shell = Some(Box::new(shell)));
                let in_tray = std::env::args().any(|a| a == tray::START_ARG);
                app = if in_tray { app.windowless() } else { app.keep_running() };
            }
            Err(e) => eprintln!("No tray icon: {e}"),
        }
    }
    app.run();
}

#[cfg(test)]
mod tests;
