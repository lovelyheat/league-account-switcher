//! Finds and starts the official Riot Client. Closing programs and Riot's sign-in file belong to
//! `riot`, which calls this once everything else is in place.

use std::path::{Path, PathBuf};

use crate::data::prefs::LaunchTarget;
use crate::riot::paths::{self, Client};

pub trait Launcher: Send + Sync {
    /// Riot Client's official launcher, from the override or the usual install places.
    fn find_client(&self, override_path: Option<&str>) -> Option<PathBuf>;
    fn start(&self, exe: &Path, target: LaunchTarget) -> Result<(), String>;
}

pub const NOT_FOUND: &str =
    "Couldn't find Riot Client. Install it, or set its path in Settings under Riot Client & League.";
pub const BAD_OVERRIDE: &str = "The Riot Client path in Settings no longer points to RiotClientServices.exe. Fix or clear it in Settings under Riot Client & League.";

pub fn arguments(target: LaunchTarget) -> &'static [&'static str] {
    match target {
        LaunchTarget::League => &["--launch-product=league_of_legends", "--launch-patchline=live"],
        LaunchTarget::RiotClient => &[],
    }
}

/// Riot Client paths named in `RiotClientInstalls.json`, as the Windows app reads them.
pub fn installs_candidates(json: &str) -> Vec<String> {
    let Ok(root) = rune::rune_json::parse_owned(json) else { return Vec::new() };
    let mut out: Vec<String> =
        ["rc_default", "rc_live", "rc_beta"].iter().filter_map(|k| root.get(k)?.as_str().map(Into::into)).collect();
    if let Some(lines) = root.get("patchlines").and_then(|p| p.as_object()) {
        out.extend(lines.iter().filter_map(|(_, v)| v.as_str().map(Into::into)));
    }
    out
}

/// The first candidate that resolves to RiotClientServices.exe on a local drive.
pub fn detect(installs_json: Option<&str>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let roots = ["C", "D", "E", "F"].map(|d| format!(r"{d}:\Riot Games\Riot Client"));
    installs_json
        .map(installs_candidates)
        .unwrap_or_default()
        .into_iter()
        .chain(roots)
        .find_map(|c| paths::resolve(Client::Riot, &c, &exists))
}

/// The real thing, used only by a windowed run.
pub struct System;

impl Launcher for System {
    fn find_client(&self, override_path: Option<&str>) -> Option<PathBuf> {
        if let Some(raw) = override_path {
            return paths::resolve(Client::Riot, raw, paths::file_exists);
        }
        let installs = std::env::var_os("ProgramData")
            .map(|d| PathBuf::from(d).join(r"Riot Games\RiotClientInstalls.json"))
            .and_then(|p| std::fs::read_to_string(p).ok());
        detect(installs.as_deref(), paths::file_exists)
    }

    fn start(&self, exe: &Path, target: LaunchTarget) -> Result<(), String> {
        if !paths::file_exists(exe) || !exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(paths::RIOT_CLIENT_EXE))
        {
            return Err(BAD_OVERRIDE.into());
        }
        let mut cmd = std::process::Command::new(exe);
        cmd.args(arguments(target));
        if let Some(dir) = exe.parent() {
            cmd.current_dir(dir);
        }
        cmd.spawn().map(drop).map_err(|e| format!("Couldn't start Riot Client: {e}."))
    }
}

/// Headless runs start nothing and look at nothing.
pub struct Offline;

impl Launcher for Offline {
    fn find_client(&self, _: Option<&str>) -> Option<PathBuf> {
        None
    }

    fn start(&self, _: &Path, _: LaunchTarget) -> Result<(), String> {
        Err("Headless runs don't start Riot Client.".into())
    }
}

#[cfg(test)]
pub mod fake {
    use std::sync::Mutex;
    use std::sync::mpsc::Receiver;

    use super::*;

    /// A launcher that starts nothing real: it records each start. With a gate, `find_client`
    /// waits for a message, so a test can press buttons while a switch is in flight.
    pub struct Fake {
        pub client: Option<PathBuf>,
        pub starts: Mutex<Vec<(PathBuf, LaunchTarget)>>,
        pub fail_start: Option<String>,
        pub gate: Mutex<Option<Receiver<()>>>,
    }

    impl Fake {
        pub fn installed() -> Fake {
            Fake {
                client: Some(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe")),
                starts: Mutex::default(),
                fail_start: None,
                gate: Mutex::default(),
            }
        }

        pub fn starts(&self) -> usize {
            self.starts.lock().unwrap().len()
        }
    }

    impl Launcher for Fake {
        fn find_client(&self, override_path: Option<&str>) -> Option<PathBuf> {
            if let Some(gate) = self.gate.lock().unwrap().as_ref() {
                gate.recv().ok();
            }
            match override_path {
                Some(raw) => paths::resolve(Client::Riot, raw, |p| self.client.as_deref() == Some(p)),
                None => self.client.clone(),
            }
        }

        fn start(&self, exe: &Path, target: LaunchTarget) -> Result<(), String> {
            if let Some(e) = &self.fail_start {
                return Err(e.clone());
            }
            self.starts.lock().unwrap().push((exe.to_owned(), target));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::Fake;
    use super::*;

    #[test]
    fn launch_arguments_follow_the_target() {
        assert_eq!(arguments(LaunchTarget::League), ["--launch-product=league_of_legends", "--launch-patchline=live"]);
        assert!(arguments(LaunchTarget::RiotClient).is_empty());
    }

    #[test]
    fn an_override_must_resolve_to_the_client() {
        let l = Fake::installed();
        assert_eq!(l.find_client(Some(r"D:\Elsewhere")), None);
        assert_eq!(l.find_client(Some(r"C:\Riot Games\Riot Client")), l.client);
    }

    #[test]
    fn detection_prefers_installs_json_and_validates_each_path() {
        let json = r#"{"rc_default":"D:/Games/Riot Client/RiotClientServices.exe","rc_live":"\\\\server\\x\\RiotClientServices.exe","patchlines":{"KeystoneFoundationLiveWin":"E:/Riot/RiotClientServices.exe"}}"#;
        assert_eq!(installs_candidates(json).len(), 3);
        let on = |set: &'static [&'static str]| move |p: &Path| set.iter().any(|s| Path::new(s) == p);
        assert_eq!(
            detect(Some(json), on(&[r"E:\Riot\RiotClientServices.exe"])),
            Some(PathBuf::from(r"E:\Riot\RiotClientServices.exe"))
        );
        assert_eq!(
            detect(Some("not json"), on(&[r"C:\Riot Games\Riot Client\RiotClientServices.exe"])),
            Some(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe"))
        );
        assert_eq!(detect(None, on(&[r"\\server\x\RiotClientServices.exe"])), None, "network paths never count");
        assert_eq!(detect(Some(json), on(&[])), None);
    }
}
