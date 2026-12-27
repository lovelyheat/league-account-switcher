//! Saved profiles, in `accounts.json` beside `prefs.json`. The Windows app's
//! files are never read or written. Each save replaces the whole file atomically. A file that
//! exists but can't be read is left as it is, and saving stays off until it is fixed or moved, so
//! nothing in it is overwritten.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rune::rune_json::{self, Value};
use switcher_core::{Account, AccountId, Day, Division, RankedSolo, Tier};

pub const FILE: &str = "accounts.json";
const VERSION: i64 = 1;

pub struct ProfileStore {
    path: Option<PathBuf>,
    blocked: Option<String>,
}

impl ProfileStore {
    /// Profiles that live only as long as this value: tests and headless runs.
    pub fn memory() -> ProfileStore {
        ProfileStore { path: None, blocked: None }
    }

    /// No folder to keep profiles in. Saving is refused rather than kept in memory, where a
    /// saved sign-in would vanish when the app closes.
    pub fn unavailable() -> (ProfileStore, Result<Vec<Account>, String>) {
        let e = "Windows didn't say where this app can keep its data (APPDATA isn't set), so accounts can't be saved.";
        (ProfileStore { path: None, blocked: Some(e.into()) }, Err(e.into()))
    }

    /// The store at `path` and what it holds. On a read error the store refuses to save.
    pub fn at(path: impl Into<PathBuf>) -> (ProfileStore, Result<Vec<Account>, String>) {
        let path = path.into();
        let loaded = load(&path);
        let blocked = loaded.as_ref().err().map(|e| format!("{e} Saving is off so the file isn't overwritten."));
        (ProfileStore { path: Some(path), blocked }, loaded)
    }

    pub fn is_blocked(&self) -> bool {
        self.blocked.is_some()
    }

    pub fn save(&mut self, accounts: &[Account]) -> Result<(), String> {
        if let Some(reason) = &self.blocked {
            return Err(reason.clone());
        }
        let Some(path) = &self.path else { return Ok(()) };
        let text = rune_json::to_string_pretty(&encode(accounts)).map_err(|e| e.to_string())?;
        write_atomic(path, text.as_bytes()).map_err(|e| format!("Couldn't save your accounts: {e}"))
    }
}

fn load(path: &Path) -> Result<Vec<Account>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Couldn't read {}: {e}.", path.display())),
    };
    decode(&text).ok_or_else(|| format!("{} isn't a saved-accounts file this version can read.", path.display()))
}

fn encode(accounts: &[Account]) -> Value {
    let profiles = accounts
        .iter()
        .map(|a| {
            let mut o = vec![
                ("id".to_owned(), Value::String(a.id.0.clone())),
                ("game_name".to_owned(), Value::String(a.game_name.clone())),
                ("tag_line".to_owned(), Value::String(a.tag_line.clone())),
                ("region".to_owned(), Value::String(a.region.clone())),
                ("created_at".to_owned(), Value::Int(a.created_at)),
            ];
            if let Some(alias) = &a.alias {
                o.push(("alias".into(), Value::String(alias.clone())));
            }
            if let Some(at) = a.last_switched_at {
                o.push(("last_confirmed_at".into(), Value::Int(at)));
            }
            if let Some(puuid) = &a.puuid {
                o.push(("puuid".into(), Value::String(puuid.clone())));
            }
            if let Some(level) = a.summoner_level {
                o.push(("level".into(), Value::Int(i64::from(level))));
            }
            if let Some(icon) = a.profile_icon_id {
                o.push(("icon".into(), Value::Int(i64::from(icon))));
            }
            if let Some(at) = a.last_synced_at {
                o.push(("synced_at".into(), Value::Int(at)));
            }
            if a.has_rank_data {
                o.push(("solo".into(), encode_rank(&a.ranked_solo)));
            }
            if a.sign_in_rejected {
                o.push(("sign_in_rejected".into(), Value::Bool(true)));
            }
            Value::Object(o)
        })
        .collect();
    Value::Object(vec![("version".into(), Value::Int(VERSION)), ("profiles".into(), Value::Array(profiles))])
}

fn encode_rank(r: &RankedSolo) -> Value {
    let mut o = vec![
        ("lp".to_owned(), Value::Int(i64::from(r.league_points))),
        ("wins".to_owned(), Value::Int(i64::from(r.wins))),
        ("losses".to_owned(), Value::Int(i64::from(r.losses))),
    ];
    if let Some(tier) = r.tier {
        o.push(("tier".into(), Value::String(tier.code().into())));
    }
    if let Some(division) = r.division {
        o.push(("division".into(), Value::String(division.numeral().into())));
    }
    if r.provisional {
        o.push(("provisional".into(), Value::Bool(true)));
    }
    if let Some(day) = r.estimated_decay {
        let (y, m, d) = day.ymd();
        o.push(("decay".into(), Value::String(format!("{y:04}-{m:02}-{d:02}"))));
    }
    Value::Object(o)
}

/// A saved rank. Anything unreadable in it falls back to unranked values rather than failing the
/// whole file, since a sync rewrites it.
fn decode_rank(v: &Value) -> RankedSolo {
    let int = |k: &str| v.get(k).and_then(Value::as_i64).and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
    let decay =
        s("decay").split('-').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>().ok().and_then(|p| match p[..] {
            [y, m, d] if (1..=12).contains(&m) && (1..=31).contains(&d) => Some(Day::from_ymd(y as i32, m, d)),
            _ => None,
        });
    let tier = Tier::parse(s("tier"));
    RankedSolo {
        tier,
        division: tier.filter(|t| !t.is_apex()).and_then(|_| Division::parse(s("division"))),
        league_points: int("lp"),
        wins: int("wins"),
        losses: int("losses"),
        estimated_decay: decay,
        provisional: v.get("provisional").and_then(Value::as_bool).unwrap_or(false),
    }
}

/// The profiles in `text`, or `None` when the file, or any profile in it, isn't one this version
/// wrote. Synced details are optional.
fn decode(text: &str) -> Option<Vec<Account>> {
    let root = rune_json::parse_owned(text).ok()?;
    if root.get("version")?.as_i64()? != VERSION {
        return None;
    }
    let mut seen = std::collections::HashSet::new();
    root.get("profiles")?
        .as_array()?
        .iter()
        .map(|p| {
            let s = |k: &str| p.get(k).and_then(Value::as_str).map(str::to_owned);
            let id = s("id").filter(|id| !id.is_empty() && seen.insert(id.clone()))?;
            let mut a = switcher_core::profile::Validated {
                game_name: s("game_name")?,
                tag_line: s("tag_line")?,
                region: s("region")?,
                alias: s("alias"),
            }
            .into_account(AccountId(id), p.get("created_at")?.as_i64()?);
            a.last_switched_at = p.get("last_confirmed_at").and_then(Value::as_i64);
            a.puuid = s("puuid").filter(|p| switcher_core::session::is_guid(p));
            let small = |k: &str| p.get(k).and_then(Value::as_i64).and_then(|n| u32::try_from(n).ok());
            a.summoner_level = small("level").filter(|l| *l > 0);
            a.profile_icon_id = small("icon");
            a.last_synced_at = p.get("synced_at").and_then(Value::as_i64);
            if let Some(solo) = p.get("solo") {
                a.ranked_solo = decode_rank(solo);
                a.has_rank_data = true;
            }
            a.sign_in_rejected = p.get("sign_in_rejected").and_then(Value::as_bool).unwrap_or(false);
            Some(a)
        })
        .collect()
}

/// Writes to a fresh sibling file, flushes it to disk, then renames it over `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension(format!("tmp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let written = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        fs::remove_file(&tmp).ok();
    }
    written
}

/// Deletes what an atomic write left in `dir` when the app was killed or the PC lost power before
/// the rename: this app's temporary files and the earlier Windows app's. `stem` limits it to one
/// file's. A file that can't be deleted now is tried again next time.
pub fn clear_unfinished(dir: &Path, stem: Option<&str>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let ours = stem.is_none_or(|s| name.strip_prefix(s).is_some_and(|rest| rest.starts_with('.')));
        if ours && is_unfinished(name) {
            fs::remove_file(entry.path()).ok();
        }
    }
}

/// `<stem>.tmp-<pid>-<n>`, or the earlier Windows app's `<file>.<32 hex digits>.tmp`.
fn is_unfinished(name: &str) -> bool {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if let Some((_, rest)) = name.rsplit_once(".tmp-") {
        return rest.split_once('-').is_some_and(|(pid, n)| digits(pid) && digits(n));
    }
    name.strip_suffix(".tmp")
        .and_then(|n| n.rsplit_once('.'))
        .is_some_and(|(_, id)| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A new profile id, unique among `taken`.
pub fn new_id(taken: &[Account], now_nanos: u128) -> AccountId {
    let mut n = now_nanos;
    loop {
        let id = AccountId(format!("p{n:x}"));
        if !taken.iter().any(|a| a.id == id) {
            return id;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use switcher_core::profile::{Draft, validate};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("switcher-store-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir.join(FILE)
    }

    fn profile(id: &str, riot_id: &str, region: &str, alias: &str) -> Account {
        let draft = Draft { riot_id: riot_id.into(), region: region.into(), alias: alias.into() };
        validate(&draft, &[]).unwrap().into_account(AccountId(id.into()), 1_700_000_000)
    }

    #[test]
    fn profiles_survive_a_restart() {
        let path = scratch("restart");
        let (mut store, loaded) = ProfileStore::at(&path);
        assert_eq!(loaded, Ok(Vec::new()), "a missing file is an empty list");
        let mut a = profile("a", "Paper Crane#ORI", "EUW", "Main");
        a.last_switched_at = Some(1_700_000_500);
        let b = profile("b", "Fjällräven#ÅÄÖ1", "KR", "");
        store.save(&[a.clone(), b.clone()]).unwrap();

        let (_, again) = ProfileStore::at(&path);
        assert_eq!(again, Ok(vec![a, b]));
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "no temporary files are left behind");
    }

    #[test]
    fn an_unreadable_file_is_kept_and_saving_stops() {
        for (name, body) in [
            ("corrupt", "{ not json"),
            ("newer", r#"{"version":2,"profiles":[]}"#),
            ("bad-entry", r#"{"version":1,"profiles":[{"id":"a","game_name":"A"}]}"#),
            (
                "dup-id",
                r#"{"version":1,"profiles":[{"id":"a","game_name":"Abc","tag_line":"EUW","region":"EUW","created_at":0},{"id":"a","game_name":"Def","tag_line":"EUW","region":"EUW","created_at":0}]}"#,
            ),
        ] {
            let path = scratch(name);
            fs::write(&path, body).unwrap();
            let (mut store, loaded) = ProfileStore::at(&path);
            assert!(loaded.is_err(), "{name}");
            assert!(store.is_blocked());
            assert!(store.save(&[profile("x", "Paper Crane#ORI", "EUW", "")]).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), body, "{name} is left untouched");
        }
    }

    #[test]
    fn a_failed_write_reports_and_leaves_the_old_file() {
        let path = scratch("blocked");
        let blocker = path.parent().unwrap().join("not-a-dir");
        fs::write(&blocker, "file").unwrap();
        let (mut store, _) = ProfileStore::at(blocker.join(FILE));
        let err = store.save(&[profile("a", "Paper Crane#ORI", "EUW", "")]).unwrap_err();
        assert!(err.starts_with("Couldn't save your accounts"), "{err}");
        assert_eq!(fs::read_to_string(&blocker).unwrap(), "file");
    }

    #[test]
    fn only_unfinished_writes_are_cleared() {
        let path = scratch("unfinished");
        let dir = path.parent().unwrap();
        let old = format!("accounts.json.{}.tmp", "0a".repeat(16));
        let kept = ["accounts.json", "p1.bin", "notes.tmp", "a.tmp-1", "a.tmp-1-x", "a.tmp--1", "x.0a0a.tmp"];
        for name in kept.iter().copied().chain(["accounts.tmp-12-0", "p1.tmp-12-3", &old]) {
            fs::write(dir.join(name), "x").unwrap();
        }
        let names = || {
            let mut n: Vec<_> =
                fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            n.sort();
            n
        };
        clear_unfinished(dir, Some("accounts"));
        assert!(names().contains(&"p1.tmp-12-3".to_owned()), "another file's is left when a stem is given");
        clear_unfinished(dir, None);
        let mut kept = kept.map(str::to_owned).to_vec();
        kept.sort();
        assert_eq!(names(), kept);
        clear_unfinished(&dir.join("missing"), None);
    }

    #[test]
    fn ids_are_unique() {
        let taken = [profile("p10", "Paper Crane#ORI", "EUW", "")];
        assert_eq!(new_id(&taken, 0x10).0, "p11");
        assert_eq!(new_id(&[], 0x10).0, "p10");
    }
}
