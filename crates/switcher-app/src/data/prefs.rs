//! The preferences the settings edit. Each one is its own key in
//! Rune's `Prefs` file, read on its own and saved the moment it changes, so a bad or missing value
//! resets that preference alone. The Riot API key is never stored here: see `apikey`.

use rune::ColorScheme;
use rune::prefs::{FromPrefsValue, Prefs, ToPrefsValue};

/// Names the data folder under `%APPDATA%`. The earlier Windows app's is under `%LOCALAPPDATA%`.
pub const APP_ID: &str = "LeagueAccountSwitcher";
pub const FILE: &str = "prefs.json";
/// What the data folder was called before. See `migrate`.
pub const OLD_APP_ID: &str = "LeagueAccountSwitcher.RunePrototype";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchTarget {
    League,
    RiotClient,
}

impl LaunchTarget {
    pub const ALL: [LaunchTarget; 2] = [LaunchTarget::League, LaunchTarget::RiotClient];

    pub fn label(self) -> &'static str {
        match self {
            LaunchTarget::League => "League of Legends",
            LaunchTarget::RiotClient => "Riot Client only",
        }
    }

    fn code(self) -> &'static str {
        match self {
            LaunchTarget::League => "league",
            LaunchTarget::RiotClient => "riot-client",
        }
    }

    fn parse(code: &str) -> Option<LaunchTarget> {
        LaunchTarget::ALL.into_iter().find(|t| t.code() == code)
    }
}

fn scheme_code(scheme: ColorScheme) -> &'static str {
    match scheme {
        ColorScheme::Light => "light",
        ColorScheme::Dark => "dark",
        _ => "system",
    }
}

fn parse_scheme(code: &str) -> Option<ColorScheme> {
    match code {
        "system" => Some(ColorScheme::System),
        "light" => Some(ColorScheme::Light),
        "dark" => Some(ColorScheme::Dark),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preferences {
    pub theme: ColorScheme,
    pub colored_rank_text: bool,
    pub show_record: bool,
    pub launch_target: LaunchTarget,
    pub riot_client_path: Option<String>,
    pub league_client_path: Option<String>,
    pub auto_sync: bool,
    pub keep_in_tray: bool,
    pub decay_alerts: bool,
    /// Unix seconds of the last decay reminder shown. A test notification doesn't set it.
    pub last_decay_alert: Option<i64>,
}

impl Default for Preferences {
    fn default() -> Preferences {
        Preferences {
            theme: ColorScheme::System,
            colored_rank_text: false,
            show_record: false,
            launch_target: LaunchTarget::League,
            riot_client_path: None,
            league_client_path: None,
            auto_sync: true,
            keep_in_tray: false,
            decay_alerts: false,
            last_decay_alert: None,
        }
    }
}

/// One preference: its key, how it reads and writes, and how an error names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pref {
    Theme,
    ColoredRankText,
    ShowRecord,
    LaunchTarget,
    RiotClientPath,
    LeagueClientPath,
    AutoSync,
    KeepInTray,
    DecayAlerts,
    LastDecayAlert,
}

impl Pref {
    #[cfg(test)]
    pub const ALL: [Pref; 10] = [
        Pref::Theme,
        Pref::ColoredRankText,
        Pref::ShowRecord,
        Pref::LaunchTarget,
        Pref::RiotClientPath,
        Pref::LeagueClientPath,
        Pref::AutoSync,
        Pref::KeepInTray,
        Pref::DecayAlerts,
        Pref::LastDecayAlert,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Pref::Theme => "theme",
            Pref::ColoredRankText => "colored_rank_text",
            Pref::ShowRecord => "show_record",
            Pref::LaunchTarget => "launch_target",
            Pref::RiotClientPath => "riot_client_path",
            Pref::LeagueClientPath => "league_client_path",
            Pref::AutoSync => "auto_sync",
            Pref::KeepInTray => "keep_in_tray",
            Pref::DecayAlerts => "decay_alerts",
            Pref::LastDecayAlert => "last_decay_alert_unix",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Pref::Theme => "the theme",
            Pref::ColoredRankText => "rank colours",
            Pref::ShowRecord => "the wins and losses setting",
            Pref::LaunchTarget => "the launch target",
            Pref::RiotClientPath => "the Riot Client path",
            Pref::LeagueClientPath => "the League Client path",
            Pref::AutoSync => "League Client sync",
            Pref::KeepInTray => "the tray setting",
            Pref::DecayAlerts => "decay alerts",
            Pref::LastDecayAlert => "the last reminder time",
        }
    }
}

fn read<T: FromPrefsValue>(store: &Prefs, pref: Pref) -> Option<T> {
    store.get(pref.key())
}

fn read_text(store: &Prefs, pref: Pref) -> Option<String> {
    read::<String>(store, pref).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

impl Preferences {
    pub fn load(store: &Prefs) -> Preferences {
        let d = Preferences::default();
        Preferences {
            theme: read::<String>(store, Pref::Theme).and_then(|c| parse_scheme(&c)).unwrap_or(d.theme),
            colored_rank_text: read(store, Pref::ColoredRankText).unwrap_or(d.colored_rank_text),
            show_record: read(store, Pref::ShowRecord).unwrap_or(d.show_record),
            launch_target: read::<String>(store, Pref::LaunchTarget)
                .and_then(|c| LaunchTarget::parse(&c))
                .unwrap_or(d.launch_target),
            riot_client_path: read_text(store, Pref::RiotClientPath),
            league_client_path: read_text(store, Pref::LeagueClientPath),
            auto_sync: read(store, Pref::AutoSync).unwrap_or(d.auto_sync),
            keep_in_tray: read(store, Pref::KeepInTray).unwrap_or(d.keep_in_tray),
            decay_alerts: read(store, Pref::DecayAlerts).unwrap_or(d.decay_alerts),
            last_decay_alert: read(store, Pref::LastDecayAlert),
        }
    }

    /// Writes one preference. On failure the file keeps what it held, and so does `self` (see
    /// `PrefStore::update`).
    fn write(&self, store: &mut Prefs, pref: Pref) -> Result<(), String> {
        fn put<T: ToPrefsValue + ?Sized>(store: &mut Prefs, pref: Pref, value: &T) -> Result<(), String> {
            store.set(pref.key(), value).map_err(|e| e.to_string())
        }
        fn put_opt<T: ToPrefsValue>(store: &mut Prefs, pref: Pref, value: Option<&T>) -> Result<(), String> {
            match value {
                Some(v) => put(store, pref, v),
                None => store.remove(pref.key()).map_err(|e| e.to_string()),
            }
        }
        match pref {
            Pref::Theme => put(store, pref, scheme_code(self.theme)),
            Pref::ColoredRankText => put(store, pref, &self.colored_rank_text),
            Pref::ShowRecord => put(store, pref, &self.show_record),
            Pref::LaunchTarget => put(store, pref, self.launch_target.code()),
            Pref::RiotClientPath => put_opt(store, pref, self.riot_client_path.as_ref()),
            Pref::LeagueClientPath => put_opt(store, pref, self.league_client_path.as_ref()),
            Pref::AutoSync => put(store, pref, &self.auto_sync),
            Pref::KeepInTray => put(store, pref, &self.keep_in_tray),
            Pref::DecayAlerts => put(store, pref, &self.decay_alerts),
            Pref::LastDecayAlert => put_opt(store, pref, self.last_decay_alert.as_ref()),
        }
    }
}

/// The preferences in memory and the store they persist to.
pub struct PrefStore {
    store: Prefs,
    pub values: Preferences,
}

impl PrefStore {
    pub fn new(store: Prefs) -> PrefStore {
        PrefStore { values: Preferences::load(&store), store }
    }

    /// Settings that live only as long as this value: tests, headless runs.
    pub fn memory() -> PrefStore {
        PrefStore::new(Prefs::memory())
    }

    /// Applies `change` to one preference and saves it alone. If the save fails, the preference
    /// goes back to what it was, here and in the store's snapshot, and the error names it.
    pub fn update(&mut self, pref: Pref, change: impl FnOnce(&mut Preferences)) -> Result<(), String> {
        let before = self.values.clone();
        change(&mut self.values);
        if self.values == before {
            return Ok(());
        }
        self.values.write(&mut self.store, pref).map_err(|e| {
            self.values = before;
            self.store.reload();
            format!("Couldn't save {}: {e}", pref.name())
        })
    }

    #[cfg(test)]
    pub fn raw(&self, pref: Pref) -> Option<rune::rune_json::Value> {
        self.store.get(pref.key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("switcher-prefs-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("prefs.json")
    }

    #[test]
    fn defaults_match_the_windows_app() {
        let p = PrefStore::memory().values;
        assert_eq!(p, Preferences::default());
        assert!(p.auto_sync, "AutoSyncWithLcu defaults on");
        assert!(!p.decay_alerts && !p.keep_in_tray && !p.colored_rank_text && !p.show_record);
        assert_eq!(p.theme, ColorScheme::System);
        assert_eq!(p.launch_target, LaunchTarget::League);
    }

    #[test]
    fn each_preference_survives_a_restart_on_its_own() {
        let path = scratch("restart");
        let mut store = PrefStore::new(Prefs::at(&path));
        store.update(Pref::Theme, |p| p.theme = ColorScheme::Dark).unwrap();
        store.update(Pref::DecayAlerts, |p| p.decay_alerts = true).unwrap();
        store.update(Pref::RiotClientPath, |p| p.riot_client_path = Some(r"C:\Riot Games\Riot Client".into())).unwrap();
        store.update(Pref::LastDecayAlert, |p| p.last_decay_alert = Some(1_800_000_000)).unwrap();

        let again = PrefStore::new(Prefs::at(&path)).values;
        assert_eq!(again.theme, ColorScheme::Dark);
        assert!(again.decay_alerts);
        assert_eq!(again.riot_client_path.as_deref(), Some(r"C:\Riot Games\Riot Client"));
        assert_eq!(again.last_decay_alert, Some(1_800_000_000));
        assert!(again.auto_sync);

        let mut store = PrefStore::new(Prefs::at(&path));
        store.update(Pref::RiotClientPath, |p| p.riot_client_path = None).unwrap();
        assert_eq!(store.raw(Pref::RiotClientPath), None, "a cleared path is removed, not stored empty");
        assert_eq!(PrefStore::new(Prefs::at(&path)).values.riot_client_path, None);
    }

    #[test]
    fn a_bad_value_resets_only_its_own_preference() {
        let path = scratch("bad-value");
        std::fs::write(
            &path,
            r#"{"theme":"sepia","decay_alerts":"yes","auto_sync":false,"launch_target":"riot-client","keep_in_tray":true}"#,
        )
        .unwrap();
        let p = PrefStore::new(Prefs::at(&path)).values;
        assert_eq!(p.theme, ColorScheme::System);
        assert!(!p.decay_alerts);
        assert!(!p.auto_sync);
        assert_eq!(p.launch_target, LaunchTarget::RiotClient);
        assert!(p.keep_in_tray);
    }

    #[test]
    fn a_file_that_does_not_parse_starts_from_defaults() {
        let path = scratch("corrupt");
        std::fs::write(&path, "{ not json").unwrap();
        let mut store = PrefStore::new(Prefs::at(&path));
        assert_eq!(store.values, Preferences::default());
        store.update(Pref::KeepInTray, |p| p.keep_in_tray = true).unwrap();
        assert!(PrefStore::new(Prefs::at(&path)).values.keep_in_tray);
    }

    #[test]
    fn a_failed_save_rolls_the_preference_back() {
        let dir = scratch("blocked");
        let blocker = dir.parent().unwrap().join("not-a-dir");
        std::fs::write(&blocker, "file").unwrap();
        let mut store = PrefStore::new(Prefs::at(blocker.join("prefs.json")));
        let err = store.update(Pref::DecayAlerts, |p| p.decay_alerts = true).unwrap_err();
        assert!(err.starts_with("Couldn't save decay alerts"), "{err}");
        assert!(!store.values.decay_alerts);
    }

    #[test]
    fn every_preference_has_its_own_key() {
        let mut keys: Vec<_> = Pref::ALL.iter().map(|p| p.key()).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), Pref::ALL.len());
    }
}
