//! Refreshes a signed-out account through the Riot Developer API with the person's own key.
//! The key is only sent to `*.api.riotgames.com`.

use std::io::Read;
use std::time::Duration;

use rune::rune_json::{self, Value};
use rune_update::transport::{HttpRequest, Transport, TransportError};
use switcher_core::sync::Snapshot;
use switcher_core::{Account, Day, RankedSolo, region};

use crate::riot::live::queue_rank;

const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BODY: u64 = 1 << 20;
const SOLO: &str = "RANKED_SOLO_5x5";

pub const LIMITED: &str = "The Riot API rate limit was reached. Try again shortly.";
pub const BAD_KEY: &str =
    "The Riot API key is invalid or expired. Update it in Settings; development keys expire every 24 hours.";

/// `Uri.EscapeDataString`.
fn escape(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn get(transport: &dyn Transport, url: String, key: &str) -> Result<Option<Value>, String> {
    let request = HttpRequest {
        url,
        headers: vec![
            ("X-Riot-Token".into(), key.into()),
            ("User-Agent".into(), "LeagueAccountSwitcher/1.0".into()),
            ("Accept".into(), "application/json".into()),
        ],
        timeout: Some(TIMEOUT),
    };
    let response = transport.get(&request).map_err(|e| match e {
        TransportError::Network(m) | TransportError::Io(m) if m.to_ascii_lowercase().contains("timed out") => {
            "The Riot API timed out. Try again later.".to_owned()
        }
        _ => "Couldn't reach the Riot API. Check your connection and try again.".to_owned(),
    })?;
    match response.status {
        200..=299 => {}
        404 => return Ok(None),
        401 | 403 => return Err(BAD_KEY.into()),
        429 => return Err(LIMITED.into()),
        s => return Err(format!("The Riot API request failed (HTTP {s}).")),
    }
    let mut body = Vec::new();
    response.body.take(MAX_BODY).read_to_end(&mut body).map_err(|_| "The Riot API reply was cut short.".to_owned())?;
    let text = std::str::from_utf8(&body).map_err(|_| "The Riot API reply wasn't readable.".to_owned())?;
    rune_json::parse_owned(text).map(Some).map_err(|_| "The Riot API reply wasn't readable.".to_owned())
}

/// The account's Riot ID, level, icon and Solo/Duo rank, or `None` when Riot has no such account
/// or its region isn't a live one. The snapshot carries the profile's own PUUID: the API's is
/// encrypted per key and never stored.
pub fn refresh(
    transport: &dyn Transport,
    key: &str,
    a: &Account,
    today: Day,
    now: i64,
) -> Result<Option<Snapshot>, String> {
    let Some(info) = region::info(&a.region) else { return Ok(None) };
    if a.game_name.trim().is_empty() || a.tag_line.trim().is_empty() {
        return Ok(None);
    }
    let route = if info.regional_route == "sea" { "asia" } else { info.regional_route };
    let url = format!(
        "https://{route}.api.riotgames.com/riot/account/v1/accounts/by-riot-id/{}/{}",
        escape(a.game_name.trim()),
        escape(a.tag_line.trim())
    );
    let Some(account) = get(transport, url, key)? else { return Ok(None) };
    let Some(api_puuid) = account.get("puuid").and_then(Value::as_str).map(escape) else { return Ok(None) };
    let platform = match info.platform_id {
        "ph2" | "th2" => "sg2",
        p => p,
    };
    let base = format!("https://{platform}.api.riotgames.com/lol");
    let Some(summoner) = get(transport, format!("{base}/summoner/v4/summoners/by-puuid/{api_puuid}"), key)? else {
        return Ok(None);
    };
    let entries = get(transport, format!("{base}/league/v4/entries/by-puuid/{api_puuid}"), key)?;
    let Some(entries) = entries.as_ref().and_then(Value::as_array) else { return Ok(None) };
    let rank = entries
        .iter()
        .find(|q| q.get("queueType").and_then(Value::as_str) == Some(SOLO))
        .map_or_else(RankedSolo::default, |q| queue_rank(q, "rank", today));
    let field = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let small = |k: &str| summoner.get(k).and_then(Value::as_i64).and_then(|n| u32::try_from(n).ok());
    Ok(Some(Snapshot {
        puuid: a.puuid.clone().unwrap_or_default(),
        game_name: field(&account, "gameName"),
        tag_line: field(&account, "tagLine"),
        level: small("summonerLevel").filter(|l| *l > 0),
        icon: small("profileIconId"),
        region: None,
        rank: Some(rank),
        fetched_at: now,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::fake::GitHub as Fake;

    fn account() -> Account {
        let draft = switcher_core::profile::Draft {
            riot_id: "faux pas#333".into(),
            region: "EUW".into(),
            alias: String::new(),
        };
        switcher_core::profile::validate(&draft, &[]).unwrap().into_account(switcher_core::AccountId("a".into()), 0)
    }

    #[test]
    fn three_requests_fill_a_snapshot_and_the_key_goes_only_to_riot() {
        let api = Fake::new(&[
            r#"{"puuid":"ENCRYPTED/PUUID","gameName":"faux pas","tagLine":"333"}"#,
            r#"{"summonerLevel":390,"profileIconId":3150}"#,
            r#"[{"queueType":"RANKED_FLEX_SR","tier":"GOLD","rank":"I"},{"queueType":"RANKED_SOLO_5x5","tier":"EMERALD","rank":"I","leaguePoints":75,"wins":63,"losses":48}]"#,
        ]);
        let s = refresh(&api, "RGAPI-x", &account(), Day::from_ymd(2026, 12, 21), 5).unwrap().unwrap();
        assert_eq!((s.level, s.icon), (Some(390), Some(3150)));
        assert_eq!(s.rank.unwrap().formatted_rank(), "Emerald I 75 LP");
        assert_eq!(s.puuid, "", "the API's PUUID is never kept");
        let requests = api.requests.lock().unwrap();
        let urls: Vec<_> = requests.iter().map(|r| r.url.as_str()).collect();
        assert_eq!(
            urls,
            [
                "https://europe.api.riotgames.com/riot/account/v1/accounts/by-riot-id/faux%20pas/333",
                "https://euw1.api.riotgames.com/lol/summoner/v4/summoners/by-puuid/ENCRYPTED%2FPUUID",
                "https://euw1.api.riotgames.com/lol/league/v4/entries/by-puuid/ENCRYPTED%2FPUUID",
            ]
        );
        assert!(requests.iter().all(|r| r.headers.iter().any(|(k, v)| k == "X-Riot-Token" && v == "RGAPI-x")));
    }

    #[test]
    fn errors_explain_and_unknown_accounts_are_skipped() {
        let day = Day::from_ymd(2026, 12, 21);
        assert_eq!(refresh(&Fake::new(&["403"]), "k", &account(), day, 0), Err(BAD_KEY.into()));
        assert!(refresh(&Fake::new(&["429"]), "k", &account(), day, 0).unwrap_err().contains("rate limit"));
        assert_eq!(refresh(&Fake::new(&["404"]), "k", &account(), day, 0), Ok(None));
        let mut nowhere = account();
        nowhere.region = String::new();
        let api = Fake::new(&[]);
        assert_eq!(refresh(&api, "k", &nowhere, day, 0), Ok(None));
        assert!(api.paths().is_empty(), "no region, no request");
    }
}
