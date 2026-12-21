//! Reads the signed-in account from Riot Client and League Client while they run, through the
//! local APIs their lockfiles open. It only reads: nothing here signs in, changes the clients or
//! leaves the PC. Ported from `LcuService`, `LcuResponseParser` and `RiotClientLocalApi`.

use std::path::{Path, PathBuf};

use rune::rune_json::{self, Value};
use rune_http::{Client, Request};
use switcher_core::sync::{QueueEntry, Snapshot};
use switcher_core::{Day, RankedSolo};

use crate::tls;

const MAX_BODY: usize = 1 << 20;
const SOLO: &str = "RANKED_SOLO_5x5";

/// Riot Client's sign-in state, when it answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub signed_in: bool,
    pub puuid: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Live {
    /// The signed-in account's details: League Client's when it runs, else Riot Client's.
    pub snapshot: Option<Snapshot>,
    pub riot_client: Option<Login>,
}

pub trait Source: Send + Sync {
    fn fetch(&self, league_override: Option<&str>, today: Day, now: i64) -> Live;
}

pub struct System {
    client: Client,
    local: PathBuf,
    program_data: PathBuf,
}

impl System {
    pub fn new() -> System {
        let var = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
        System { client: tls::local_client(), local: var("LOCALAPPDATA"), program_data: var("ProgramData") }
    }

    fn get(&self, lock: &Lockfile, path: &str) -> Option<Value> {
        let request = Request::get(format!("https://{}:{}{path}", tls::HOST, lock.port))
            .header("Authorization", format!("Basic {}", base64(format!("riot:{}", lock.password).as_bytes())))
            .header("Accept", "application/json");
        let response = self.client.send(&request).ok()?;
        if response.status() != 200 {
            return None;
        }
        let body = response.read_to_end_limited(MAX_BODY).ok()?;
        rune_json::parse_owned(std::str::from_utf8(&body).ok()?).ok()
    }

    fn league(&self, lock: &Lockfile, today: Day, now: i64) -> Option<Snapshot> {
        let summoner = self.get(lock, "/lol-summoner/v1/current-summoner")?;
        let mut snapshot = parse_summoner(&summoner, now)?;
        snapshot.rank = self.get(lock, "/lol-ranked/v1/current-ranked-stats").and_then(|r| parse_ranked(&r, today));
        snapshot.region = self.get(lock, "/riotclient/region-locale").and_then(|r| parse_region(&r));
        Some(snapshot)
    }
}

impl Source for System {
    fn fetch(&self, league_override: Option<&str>, today: Day, now: i64) -> Live {
        let riot = read_lockfile(&self.local.join(r"Riot Games\Riot Client\Config\lockfile"))
            .and_then(|lock| self.get(&lock, "/player-session-lifecycle/v1/session"))
            .map(|v| parse_session(&v, now));
        let league = league_dirs(league_override, &self.program_data)
            .iter()
            .find_map(|dir| read_lockfile(&dir.join("lockfile")))
            .and_then(|lock| self.league(&lock, today, now));
        let snapshot = league.or_else(|| riot.as_ref().and_then(|(_, s)| s.clone()));
        Live { snapshot, riot_client: riot.map(|(login, _)| login) }
    }
}

/// `name:pid:port:password:protocol`, as both clients write it. The password is only ever sent
/// back to that client on 127.0.0.1.
pub struct Lockfile {
    port: u16,
    password: String,
}

pub fn parse_lockfile(text: &str) -> Option<Lockfile> {
    let [name, pid, port, password, protocol] = text.trim().split(':').collect::<Vec<_>>()[..] else {
        return None;
    };
    let pid: u32 = pid.parse().ok()?;
    let port: u16 = port.parse().ok()?;
    (!name.is_empty() && pid != 0 && port != 0 && !password.is_empty() && protocol == "https")
        .then(|| Lockfile { port, password: password.into() })
}

fn read_lockfile(path: &Path) -> Option<Lockfile> {
    use std::io::Read;
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // The clients keep their lockfile open; share everything so reading never gets in their way.
    #[cfg(windows)]
    options.share_mode(0x1 | 0x2 | 0x4);
    let mut text = String::new();
    options.open(path).ok()?.take(4096).read_to_string(&mut text).ok()?;
    parse_lockfile(&text)
}

/// Where League Client may be installed: the override (a folder or `LeagueClient.exe`), then
/// what Riot's install metadata says, then the default folders.
fn league_dirs(league_override: Option<&str>, program_data: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(raw) = league_override.map(str::trim).filter(|r| !r.is_empty()) {
        let path = PathBuf::from(raw);
        dirs.push(if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            path.parent().map(Path::to_owned).unwrap_or(path)
        } else {
            path
        });
    }
    let metadata =
        program_data.join(r"Riot Games\Metadata\league_of_legends.live\league_of_legends.live.product_settings.yaml");
    if let Some(dir) = std::fs::read_to_string(metadata).ok().as_deref().and_then(install_path) {
        dirs.push(dir);
    }
    dirs.extend(["C", "D", "E", "F"].map(|d| PathBuf::from(format!(r"{d}:\Riot Games\League of Legends"))));
    dirs
}

/// `product_install_full_path` from Riot's product settings YAML.
pub fn install_path(yaml: &str) -> Option<PathBuf> {
    yaml.lines().find_map(|line| {
        let value = line.trim().strip_prefix("product_install_full_path:")?.trim().trim_matches('"');
        (!value.is_empty()).then(|| PathBuf::from(value))
    })
}

fn string(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(Into::into)
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

/// `/lol-summoner/v1/current-summoner`.
pub fn parse_summoner(v: &Value, now: i64) -> Option<Snapshot> {
    Some(Snapshot {
        puuid: string(v, "puuid")?,
        game_name: string(v, "gameName").or_else(|| string(v, "displayName")).unwrap_or_default(),
        tag_line: string(v, "tagLine").unwrap_or_default(),
        level: int(v, "summonerLevel").and_then(|l| u32::try_from(l).ok()).filter(|l| *l > 0),
        icon: int(v, "profileIconId").and_then(|i| u32::try_from(i).ok()),
        region: None,
        rank: None,
        fetched_at: now,
    })
}

/// A Solo/Duo entry, from League Client (`division`, `warnings.daysUntilDecay`) or the Riot API
/// (`rank`).
pub fn queue_rank(q: &Value, division_key: &str, today: Day) -> RankedSolo {
    let tier = string(q, "tier").unwrap_or_default();
    let division = string(q, division_key).unwrap_or_default();
    let n = |k: &str| int(q, k).and_then(|n| i32::try_from(n).ok()).unwrap_or(0);
    QueueEntry {
        tier: &tier,
        division: &division,
        league_points: n("leaguePoints"),
        wins: n("wins"),
        losses: n("losses"),
        provisional: q.get("isProvisional").and_then(Value::as_bool).unwrap_or(false),
        days_until_decay: q.get("warnings").and_then(|w| int(w, "daysUntilDecay")).and_then(|d| i32::try_from(d).ok()),
    }
    .into_rank(today)
}

/// `/lol-ranked/v1/current-ranked-stats`: the Solo/Duo standing, unranked when the queue is
/// missing, or `None` when the reply holds no queues at all.
pub fn parse_ranked(v: &Value, today: Day) -> Option<RankedSolo> {
    let map = v.get("queueMap").filter(|m| m.is_object());
    if let Some(solo) = map.and_then(|m| m.get(SOLO)).filter(|s| s.is_object()) {
        return Some(queue_rank(solo, "division", today));
    }
    let list = v.get("queues").and_then(Value::as_array);
    if let Some(solo) = list.and_then(|l| l.iter().find(|q| q.get("queueType").and_then(Value::as_str) == Some(SOLO))) {
        return Some(queue_rank(solo, "division", today));
    }
    (map.is_some() || list.is_some()).then(RankedSolo::default)
}

/// `/riotclient/region-locale`.
pub fn parse_region(v: &Value) -> Option<String> {
    string(v, "region").or_else(|| string(v, "webRegion")).and_then(|r| switcher_core::region::known(&r))
}

/// Riot Client's `/player-session-lifecycle/v1/session`: whether it's signed in, and the account's
/// Riot ID, level, icon and region when it is. Its tokens are never read.
pub fn parse_session(v: &Value, now: i64) -> (Login, Option<Snapshot>) {
    let puuid = string(v, "puuid");
    let signed_in = string(v, "loginState").is_some_and(|s| s.eq_ignore_ascii_case("Authorized")) && puuid.is_some();
    let login = Login { signed_in, puuid: puuid.clone() };
    let Some(puuid) = puuid.filter(|_| signed_in) else { return (login, None) };
    let riot_id = v.get("riotID");
    let user = v.get("userInfo").filter(|u| u.is_object());
    let account = user.and_then(|u| u.get("acct"));
    let pick = |a: Option<&Value>, ka: &str, b: Option<&Value>, kb: &str| {
        a.and_then(|a| string(a, ka)).or_else(|| b.and_then(|b| string(b, kb))).unwrap_or_default()
    };
    let lol = user.and_then(|u| u.get("lol_account"));
    let region = user.and_then(|u| {
        u.get("region")
            .and_then(|r| string(r, "id").or_else(|| string(r, "tag")))
            .or_else(|| u.get("lol").and_then(|l| string(l, "cpid").or_else(|| string(l, "pid"))))
            .or_else(|| string(u, "original_platform_id"))
    });
    let snapshot = Snapshot {
        puuid,
        game_name: pick(riot_id, "gameName", account, "game_name"),
        tag_line: pick(riot_id, "tagLine", account, "tag_line"),
        level: lol.and_then(|l| int(l, "summoner_level")).and_then(|l| u32::try_from(l).ok()).filter(|l| *l > 0),
        icon: lol.and_then(|l| int(l, "profile_icon")).and_then(|i| u32::try_from(i).ok()),
        region: region.and_then(|r| switcher_core::region::known(&r)),
        rank: None,
        fetched_at: now,
    };
    (login, Some(snapshot))
}

pub fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ABC[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: &str = "5f306839-d26c-5fbd-b1c9-a8a85e9b8101";

    fn json(text: &str) -> Value {
        rune_json::parse_owned(text).unwrap()
    }

    fn today() -> Day {
        Day::from_ymd(2026, 12, 21)
    }

    #[test]
    fn lockfiles_need_every_part_and_https() {
        let lock = parse_lockfile("LeagueClient:1234:61234:s3cret-pw:https\n").unwrap();
        assert_eq!((lock.port, lock.password.as_str()), (61234, "s3cret-pw"));
        for bad in [
            "",
            "LeagueClient:1234:61234:pw",
            "LeagueClient:0:61234:pw:https",
            "LeagueClient:1234:0:pw:https",
            "LeagueClient:1234:70000:pw:https",
            "LeagueClient:1234:61234::https",
            "LeagueClient:1234:61234:pw:http",
            ":1234:61234:pw:https",
        ] {
            assert!(parse_lockfile(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn the_install_path_comes_from_riots_metadata() {
        let yaml = "product_install_full_path: \"D:/Riot Games/League of Legends\"\nproduct_install_root: \"D:/\"\n";
        assert_eq!(install_path(yaml), Some(PathBuf::from("D:/Riot Games/League of Legends")));
        assert_eq!(install_path("other: 1"), None);
        let dirs = league_dirs(Some(r"E:\LoL\LeagueClient.exe"), Path::new(r"Z:\nowhere"));
        assert_eq!(dirs[0], PathBuf::from(r"E:\LoL"));
    }

    #[test]
    fn league_client_replies_become_a_snapshot() {
        let summoner = json(&format!(
            r#"{{"puuid":"{P}","gameName":"faux pas","tagLine":"333","summonerLevel":390,"profileIconId":3150,"displayName":""}}"#
        ));
        let s = parse_summoner(&summoner, 9).unwrap();
        assert_eq!(
            (s.game_name.as_str(), s.tag_line.as_str(), s.level, s.icon),
            ("faux pas", "333", Some(390), Some(3150))
        );
        assert!(parse_summoner(&json(r#"{"gameName":"x"}"#), 9).is_none(), "no PUUID, no snapshot");

        let ranked = json(
            r#"{"queueMap":{"RANKED_SOLO_5x5":{"tier":"EMERALD","division":"I","leaguePoints":75,"wins":63,"losses":48,"isProvisional":false,"warnings":null}}}"#,
        );
        assert_eq!(parse_ranked(&ranked, today()).unwrap().formatted_rank(), "Emerald I 75 LP");
        let listed = json(
            r#"{"queues":[{"queueType":"RANKED_FLEX_SR","tier":"GOLD"},{"queueType":"RANKED_SOLO_5x5","tier":"DIAMOND","division":"II","leaguePoints":10,"warnings":{"daysUntilDecay":4}}]}"#,
        );
        let diamond = parse_ranked(&listed, today()).unwrap();
        assert_eq!((diamond.formatted_rank().as_str(), diamond.days_to_decay(today())), ("Diamond II 10 LP", Some(4)));
        assert_eq!(parse_ranked(&json(r#"{"queueMap":{}}"#), today()), Some(RankedSolo::default()));
        assert_eq!(parse_ranked(&json("{}"), today()), None);

        assert_eq!(parse_region(&json(r#"{"region":"EUW","webRegion":"euw"}"#)).as_deref(), Some("EUW"));
        assert_eq!(parse_region(&json(r#"{"region":""}"#)), None);
    }

    #[test]
    fn riot_clients_session_gives_level_and_icon_but_never_tokens() {
        let body = format!(
            r#"{{"loginState":"Authorized","puuid":"{P}","accessToken":{{"token":"SECRET"}},"riotID":{{"gameName":"faux pas","tagLine":"333"}},
            "userInfo":{{"region":{{"id":"EUW1","tag":"euw"}},"lol_account":{{"summoner_level":390,"profile_icon":3150}}}}}}"#
        );
        let (login, snapshot) = parse_session(&json(&body), 7);
        assert_eq!(login, Login { signed_in: true, puuid: Some(P.into()) });
        let s = snapshot.unwrap();
        assert_eq!(
            (s.riot_id(), s.level, s.icon, s.region.as_deref()),
            ("faux pas#333".into(), Some(390), Some(3150), Some("EUW"))
        );
        assert!(!format!("{s:?}").contains("SECRET"));

        let (login, snapshot) = parse_session(&json(r#"{"loginState":"NotLoggedIn"}"#), 7);
        assert_eq!((login.signed_in, snapshot), (false, None));
    }

    /// Reads the clients running on this PC: `cargo test -p switcher-app -- --ignored live_clients`.
    /// Prints no token or password.
    #[test]
    #[ignore = "needs Riot Client or League Client running"]
    fn live_clients() {
        let live = System::new().fetch(None, today(), 0);
        let s = live.snapshot.expect("a running client answered over Riot's TLS");
        println!(
            "signed in: {:?}; {}#{} level {:?} icon {:?} region {:?} rank {:?}",
            live.riot_client.map(|l| l.signed_in),
            s.game_name,
            s.tag_line,
            s.level,
            s.icon,
            s.region,
            s.rank.map(|r| r.formatted_rank())
        );
    }

    #[test]
    fn basic_auth_is_standard_base64() {
        assert_eq!(base64(b"riot:pw"), "cmlvdDpwdw==");
        assert_eq!(base64(b"riot:pwd"), "cmlvdDpwd2Q=");
        assert_eq!(base64(b"riot:pwd1"), "cmlvdDpwd2Qx");
        assert_eq!(base64(b""), "");
    }

    trait RiotId {
        fn riot_id(&self) -> String;
    }

    impl RiotId for Snapshot {
        fn riot_id(&self) -> String {
            format!("{}#{}", self.game_name, self.tag_line)
        }
    }
}
