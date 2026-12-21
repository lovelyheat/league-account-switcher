//! Riot Client and League Client path overrides, checked as `RiotClientPathDiscovery` checks them:
//! a fully qualified path on a local drive that names the executable or the folder holding it.

use std::path::{Component, Path, PathBuf, Prefix};

pub const RIOT_CLIENT_EXE: &str = "RiotClientServices.exe";
pub const LEAGUE_CLIENT_EXE: &str = "LeagueClient.exe";

pub const RIOT_PATH_ERROR: &str =
    "Riot Client override must point to RiotClientServices.exe or the folder containing it on a local drive.";
pub const LEAGUE_PATH_ERROR: &str = "League Client override must point to LeagueClient.exe or the League of Legends folder containing it on a local drive.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Client {
    Riot,
    League,
}

impl Client {
    pub fn error(self) -> &'static str {
        match self {
            Client::Riot => RIOT_PATH_ERROR,
            Client::League => LEAGUE_PATH_ERROR,
        }
    }
}

/// What the person typed, without surrounding spaces or quotes; `None` when that leaves nothing.
pub fn clean(raw: &str) -> Option<String> {
    Some(raw.trim().trim_matches('"').trim()).filter(|s| !s.is_empty()).map(Into::into)
}

/// A drive-letter path such as `C:\Riot Games`, with `/` read as `\`, `.` and `..` resolved and
/// no trailing separator. UNC and device paths (`\\server`, `\\?\`) and relative paths are refused.
fn normalize(raw: &str) -> Option<PathBuf> {
    let path = raw.trim().trim_matches('"').replace('/', "\\");
    let bytes = path.as_bytes();
    let drive = bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if path.contains('\0') || path.starts_with("\\\\") || !drive {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    for part in path[3..].split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            name => out.push(name.trim_end_matches([' ', '.']).to_owned()),
        }
    }
    let mut full = PathBuf::from(format!("{}:\\", path[..1].to_ascii_uppercase()));
    full.extend(out);
    Some(full)
}

fn file_name_is(path: &Path, name: &str) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// The executable an override resolves to, or `None` when it doesn't point at one. `exists`
/// answers whether a file is there.
pub fn resolve(client: Client, raw: &str, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let custom = normalize(raw)?;
    let exe = match client {
        Client::Riot if file_name_is(&custom, RIOT_CLIENT_EXE) => custom,
        Client::Riot => custom.join(RIOT_CLIENT_EXE),
        Client::League if file_name_is(&custom, LEAGUE_CLIENT_EXE) => custom,
        Client::League if custom.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) => return None,
        Client::League => custom.join(LEAGUE_CLIENT_EXE),
    };
    exists(&exe).then_some(exe)
}

/// Whether `path` lives on a local drive letter, as `normalize` requires.
pub fn is_drive_path(path: &Path) -> bool {
    matches!(path.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)))
}

pub fn file_exists(path: &Path) -> bool {
    is_drive_path(path) && path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(paths: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p: &Path| paths.iter().any(|q| q.eq_ignore_ascii_case(&p.to_string_lossy()))
    }

    #[test]
    fn a_riot_override_names_the_exe_or_its_folder() {
        let disk = at(&[r"C:\Riot Games\Riot Client\RiotClientServices.exe"]);
        let want = Some(PathBuf::from(r"C:\Riot Games\Riot Client\RiotClientServices.exe"));
        assert_eq!(resolve(Client::Riot, r#" "C:\Riot Games\Riot Client" "#, &disk), want);
        assert_eq!(resolve(Client::Riot, r"c:/Riot Games/Riot Client/", &disk), want);
        assert!(resolve(Client::Riot, r"C:\Riot Games\Riot Client\riotclientservices.EXE", &disk).is_some());
        assert_eq!(resolve(Client::Riot, r"C:\Riot Games\x\..\Riot Client\.", &disk), want);
        assert_eq!(resolve(Client::Riot, r"C:\Riot Games", &disk), None);
    }

    #[test]
    fn a_league_override_names_league_client_exe_or_its_folder() {
        let disk = at(&[r"D:\Games\League of Legends\LeagueClient.exe"]);
        let want = Some(PathBuf::from(r"D:\Games\League of Legends\LeagueClient.exe"));
        assert_eq!(resolve(Client::League, r"D:\Games\League of Legends", &disk), want);
        assert_eq!(resolve(Client::League, r"D:\Games\League of Legends\LeagueClient.exe", &disk), want);
        assert_eq!(resolve(Client::League, r"D:\Games\League of Legends\Other.exe", &disk), None);
    }

    #[test]
    fn network_relative_and_malformed_paths_are_refused() {
        let anything = |_: &Path| true;
        for raw in
            [r"\\server\share\Riot Client", r"\\?\C:\Riot Client", r"Riot Client", r"C:Riot", "C:\\a\0b", "", "  \"\" "]
        {
            assert_eq!(resolve(Client::Riot, raw, anything), None, "{raw:?}");
        }
    }

    #[test]
    fn clean_trims_spaces_and_quotes() {
        assert_eq!(clean(r#"  "C:\Riot Games"  "#).as_deref(), Some(r"C:\Riot Games"));
        assert_eq!(clean(" \"\" "), None);
        assert_eq!(clean(""), None);
    }
}
