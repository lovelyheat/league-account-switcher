//! Reads who a Riot Client sign-in file (`RiotGamesPrivateSettings.yaml`) belongs to, as the C#
//! `RiotYamlSessionParser` does. Riot writes a small, regular subset of YAML, so this reads lines,
//! not YAML in general. It returns only whether a sign-in is present, its PUUID and its region,
//! never a token.

use crate::region;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    pub has_session: bool,
    pub puuid: Option<String>,
    pub region: Option<String>,
}

/// Bytes of a sign-in file. They are zeroed on drop and never printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Vec<u8>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Secret {
        Secret(bytes)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn info(&self) -> SessionInfo {
        parse(&String::from_utf8_lossy(&self.0))
    }

    /// Tells two copies of the file apart within one run. Not a secure hash, and never stored.
    pub fn fingerprint(&self) -> u64 {
        use std::hash::{DefaultHasher, Hasher};
        let mut h = DefaultHasher::new();
        h.write(&self.0);
        h.finish()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secret({} bytes)", self.0.len())
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.iter_mut().for_each(|b| *b = 0);
        // Keeps the zeroing from being dropped as a dead store.
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}

const LEGACY_COOKIES: &str = "riot-login/persist/session/cookies";
const PSL_PARENT: &str = "psl/authorization";
const PSL_CLIENT: &str = "psl/authorization/riot-client";

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    parent: String,
    item: usize,
    key: String,
    value: String,
}

pub fn parse(yaml: &str) -> SessionInfo {
    let entries = entries(yaml);

    let mut cookies: Vec<(usize, Option<&str>, Option<&str>)> = Vec::new();
    for e in entries.iter().filter(|e| e.parent == LEGACY_COOKIES) {
        let slot = match cookies.iter().position(|c| c.0 == e.item) {
            Some(i) => i,
            None => {
                cookies.push((e.item, None, None));
                cookies.len() - 1
            }
        };
        match e.key.as_str() {
            "name" => cookies[slot].1 = Some(&e.value),
            "value" => cookies[slot].2 = Some(&e.value),
            _ => {}
        }
    }
    let cookies: Vec<(&str, &str)> = cookies
        .into_iter()
        .filter_map(|(_, name, value)| Some((name.unwrap_or(""), value.filter(|v| !v.trim().is_empty())?)))
        .collect();
    let legacy_puuid = cookies.iter().find(|c| c.0 == "sub").map(|c| c.1.to_owned());
    let legacy_session = cookies.iter().any(|c| c.0 == "ssid");

    let psl: Vec<&Entry> = entries.iter().filter(|e| !e.value.trim().is_empty() && is_psl(e)).collect();
    let puuid = legacy_puuid.or_else(|| psl_puuid(&psl));

    SessionInfo { has_session: legacy_session || !psl.is_empty(), puuid, region: find_region(&entries) }
}

fn is_psl(e: &Entry) -> bool {
    (e.parent == PSL_PARENT && e.key == "riot-client")
        || e.parent == PSL_CLIENT
        || e.parent.strip_prefix(PSL_CLIENT).is_some_and(|rest| rest.starts_with('/'))
}

fn psl_puuid(psl: &[&Entry]) -> Option<String> {
    psl.iter()
        .find(|e| matches!(e.key.as_str(), "sub" | "puuid" | "subject") && is_guid(&e.value))
        .map(|e| e.value.clone())
        .or_else(|| psl.iter().find_map(|e| jwt_sub(&e.value)))
}

pub fn is_guid(s: &str) -> bool {
    let s = s.strip_prefix('{').and_then(|s| s.strip_suffix('}')).unwrap_or(s);
    let groups = [8, 4, 4, 4, 12];
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() == 1 {
        return s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit());
    }
    parts.len() == 5 && parts.iter().zip(groups).all(|(p, n)| p.len() == n && p.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The `sub` claim of a three-part JWT, when it is a GUID. The signature is not checked: the
/// value only says which saved account a file belongs to.
fn jwt_sub(token: &str) -> Option<String> {
    let mut parts = token.split('.');
    let (_, payload, _) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || payload.is_empty() {
        return None;
    }
    let json = String::from_utf8(base64url(payload)?).ok()?;
    let sub = json_string_field(&json, "sub")?;
    is_guid(&sub).then_some(sub)
}

fn base64url(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The string value of a top-level `"key": "value"` pair in compact JSON.
fn json_string_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let mut rest = json;
    while let Some(at) = rest.find(&needle) {
        let after = rest[at + needle.len()..].trim_start();
        if let Some(value) = after.strip_prefix(':').map(str::trim_start).and_then(|v| v.strip_prefix('"')) {
            return value.split('"').next().map(Into::into);
        }
        rest = &rest[at + needle.len()..];
    }
    None
}

fn find_region(entries: &[Entry]) -> Option<String> {
    let valid = |v: &str| {
        let code = region::normalize(v);
        (code == "PBE" || region::info(v).is_some()).then_some(code)
    };
    entries
        .iter()
        .filter(|e| e.key == "region")
        .chain(entries.iter().filter(|e| e.key == "affinity"))
        .find_map(|e| valid(&e.value))
}

fn entries(yaml: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    let mut parents: Vec<(usize, String)> = Vec::new();
    let mut item = 0;
    for raw in yaml.trim_start_matches('\u{feff}').split('\n') {
        let line = raw.trim_end();
        let mut content = line.trim_start();
        if content.is_empty() || content.starts_with('#') {
            continue;
        }
        let mut indent = line.len() - content.len();
        if content == "-" || content.starts_with("- ") {
            parents.retain(|p| p.0 <= indent);
            item += 1;
            content = content[1..].trim_start();
            if content.is_empty() {
                continue;
            }
            indent = line.len() - content.len();
        }
        let separator = if content.ends_with(':') && !content.contains(": ") {
            content.len() - 1
        } else {
            match content.find(": ") {
                Some(i) => i,
                None => continue,
            }
        };
        parents.retain(|p| p.0 < indent);
        let key = content[..separator].trim().trim_matches(['"', '\'']).to_owned();
        let raw_value = content[separator + 1..].trim();
        if raw_value.is_empty() || raw_value.starts_with('#') {
            parents.push((indent, key));
        } else {
            let parent = parents.iter().map(|p| p.1.as_str()).collect::<Vec<_>>().join("/");
            out.push(Entry { parent, item, key, value: scalar(raw_value) });
        }
    }
    out
}

fn scalar(raw: &str) -> String {
    let first = raw.chars().next().unwrap_or(' ');
    if first == '"' || first == '\'' {
        return raw[1..].find(first).map_or_else(String::new, |end| raw[1..=end].to_owned());
    }
    let value = raw.find(" #").map_or(raw, |i| raw[..i].trim_end());
    if matches!(value, "~" | "null" | "Null" | "NULL" | "{}" | "[]") { String::new() } else { value.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PUUID: &str = "11111111-2222-3333-4444-555555555555";

    fn signed_in() -> String {
        format!(
            r#"riot-login:
    persist:
        region: "EUW1"
        session:
            cookies:
            -   domain: "auth.riotgames.com"
                hostOnly: true
                name: "ssid"
                path: "/"
                value: "eyJhbGciOi.payload:with#symbols"
            -   domain: "riotgames.com"
                name: "sub"
                value: "{PUUID}"
rso-authenticator:
    tdid:
        name: "tdid"
        value: "device"
"#
        )
    }

    fn info(has_session: bool, puuid: Option<&str>, region: Option<&str>) -> SessionInfo {
        SessionInfo { has_session, puuid: puuid.map(Into::into), region: region.map(Into::into) }
    }

    #[test]
    fn signed_in_file_yields_session_puuid_and_region() {
        assert_eq!(parse(&signed_in()), info(true, Some(PUUID), Some("EUW")));
    }

    #[test]
    fn crlf_and_byte_order_mark_are_tolerated() {
        let yaml = format!("\u{feff}{}", signed_in().replace('\n', "\r\n"));
        assert_eq!(parse(&yaml), info(true, Some(PUUID), Some("EUW")));
    }

    #[test]
    fn other_list_layouts_and_scalar_styles_are_supported() {
        let yaml = format!(
            "riot-login:\n  persist:\n    session:\n      cookies:\n        # indented list, value before name\n        - value: plain-token\n          name: 'ssid'\n        -\n          name: sub\n          value: {PUUID} # trailing comment\n"
        );
        assert_eq!(parse(&yaml), info(true, Some(PUUID), None));
    }

    #[test]
    fn only_ssid_makes_a_session() {
        for (cookie, expected) in [("ssid", true), ("sub", false), ("tdid", false), ("clid", false)] {
            let yaml = format!(
                "riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: \"{cookie}\"\n                value: \"x\"\n"
            );
            assert_eq!(parse(&yaml).has_session, expected, "{cookie}");
        }
    }

    #[test]
    fn signed_out_or_empty_files_have_no_session() {
        for yaml in [
            "",
            "not yaml at all",
            "riot-login:\n    persist: null",
            "riot-login:\n    persist:\n        session:\n            cookies: []",
            "riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: ssid\n                value: \"\"",
            "riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: ssid\n                value: null",
            "rso-authenticator:\n    tdid:\n        name: \"tdid\"\n        value: \"device\"",
            "other:\n    cookies:\n    -   name: ssid\n        value: x",
        ] {
            assert_eq!(parse(yaml), SessionInfo::default(), "{yaml:?}");
        }
    }

    #[test]
    fn cookie_fields_do_not_leak_between_list_items() {
        let yaml = "riot-login:\n    persist:\n        session:\n            cookies:\n            -   name: \"ssid\"\n            -   name: \"clid\"\n                value: \"x\"\n";
        assert!(!parse(yaml).has_session);
    }

    #[test]
    fn psl_authorization_null_is_not_a_session() {
        let yaml = "psl:\n    authorization:\n        riot-client: null\nrso-authenticator:\n    tdid:\n        name: \"tdid\"\n        value: \"device-token\"\n";
        assert_eq!(parse(yaml), SessionInfo::default());
    }

    #[test]
    fn psl_authorization_scalar_and_nested_formats_are_recognized() {
        let scalar = "psl:\n    authorization:\n        riot-client: \"opaque-encrypted-refresh-token\"\n";
        assert_eq!(parse(scalar), info(true, None, None));
        let nested = format!(
            "psl:\n    authorization:\n        riot-client:\n            refreshToken: \"rt-123\"\n            sub: \"{PUUID}\"\n"
        );
        assert_eq!(parse(&nested), info(true, Some(PUUID), None));
    }

    fn b64url(bytes: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let n = chunk.iter().enumerate().fold(0u32, |acc, (i, b)| acc | u32::from(*b) << (16 - 8 * i));
            for i in 0..=chunk.len() {
                out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
            }
        }
        out
    }

    #[test]
    fn psl_authorization_extracts_puuid_from_jwt_payload() {
        let payload = b64url(format!("{{\"sub\":\"{PUUID}\",\"iss\":\"https://auth.riotgames.com\"}}").as_bytes());
        let yaml = format!(
            "psl:\n    authorization:\n        riot-client:\n            id_token: \"eyJhbGciOiJSUzI1NiJ9.{payload}.signature\"\n            is_dpop_bound: false\n"
        );
        assert_eq!(parse(&yaml), info(true, Some(PUUID), None));
    }

    #[test]
    fn a_jwt_whose_sub_is_not_a_guid_names_no_one() {
        let payload = b64url(br#"{"sub":"not-a-guid"}"#);
        let yaml = format!("psl:\n    authorization:\n        riot-client:\n            id_token: \"a.{payload}.c\"\n");
        assert_eq!(parse(&yaml), info(true, None, None));
    }

    #[test]
    fn secrets_never_print_their_bytes() {
        let s = Secret::new(b"refresh_token: hunter2".to_vec());
        assert_eq!(format!("{s:?}"), "Secret(22 bytes)");
    }

    #[test]
    fn guids_in_every_layout_riot_uses() {
        assert!(is_guid(PUUID));
        assert!(is_guid("11111111222233334444555555555555"));
        assert!(!is_guid(&"x".repeat(78)));
        assert!(!is_guid("1111-2222"));
    }
}
