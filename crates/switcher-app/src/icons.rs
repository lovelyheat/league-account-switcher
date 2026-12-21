//! Profile icons from Riot's Data Dragon CDN, cached as PNG files beside the profiles so each is
//! downloaded once. Ported from `AssetCacheService`.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rune::rune_json::{self, Value};
use rune_update::transport::{HttpRequest, Transport};

const CDN: &str = "https://ddragon.leagueoflegends.com";
const FALLBACK_VERSION: &str = "15.1.1";
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_ICON: u64 = 512 << 10;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

pub const DIR: &str = r"cache\icons";

fn fetch(transport: &dyn Transport, url: String, limit: u64) -> Option<Vec<u8>> {
    let request = HttpRequest {
        url,
        headers: vec![("User-Agent".into(), "LeagueAccountSwitcher/1.0".into())],
        timeout: Some(TIMEOUT),
    };
    let response = transport.get(&request).ok()?;
    if !(200..300).contains(&response.status) {
        return None;
    }
    let mut body = Vec::new();
    response.body.take(limit + 1).read_to_end(&mut body).ok()?;
    (body.len() as u64 <= limit).then_some(body)
}

/// The newest Data Dragon version, else a known one.
pub fn version(transport: &dyn Transport) -> String {
    fetch(transport, format!("{CDN}/api/versions.json"), 64 << 10)
        .and_then(|body| rune_json::parse_owned(std::str::from_utf8(&body).ok()?).ok())
        .and_then(|v| v.as_array()?.first().and_then(Value::as_str).map(str::to_owned))
        .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit() || b == b'.'))
        .unwrap_or_else(|| FALLBACK_VERSION.into())
}

fn path(dir: &Path, id: u32) -> PathBuf {
    dir.join(format!("{id}.png"))
}

/// Each icon's PNG bytes, from the cache or downloaded into it. Icons that can't be had are left
/// out, to be tried again on the next sync.
pub fn load(transport: &dyn Transport, dir: Option<&Path>, ids: &[u32]) -> Vec<(u32, Vec<u8>)> {
    let mut latest = None;
    ids.iter()
        .filter_map(|&id| {
            if let Some(bytes) = dir.and_then(|d| std::fs::read(path(d, id)).ok()).filter(|b| b.starts_with(PNG)) {
                return Some((id, bytes));
            }
            let v = latest.get_or_insert_with(|| version(transport));
            let bytes = fetch(transport, format!("{CDN}/cdn/{v}/img/profileicon/{id}.png"), MAX_ICON)
                .filter(|b| b.starts_with(PNG))?;
            if let Some(d) = dir {
                crate::store::write_atomic(&path(d, id), &bytes).ok();
            }
            Some((id, bytes))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::fake::GitHub as Fake;

    /// Answers versions.json, then every icon with a tiny PNG, and records the URLs.
    struct Cdn(std::sync::Mutex<Vec<String>>);

    impl Transport for Cdn {
        fn get(
            &self,
            req: &HttpRequest,
        ) -> Result<rune_update::transport::HttpResponse, rune_update::transport::TransportError> {
            self.0.lock().unwrap().push(req.url.clone());
            let body = if req.url.ends_with("versions.json") {
                br#"["16.1.1","16.0.1"]"#.to_vec()
            } else {
                [PNG, b"px"].concat()
            };
            Ok(rune_update::transport::HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: Box::new(std::io::Cursor::new(body)),
            })
        }
    }

    #[test]
    fn icons_download_once_then_come_from_the_cache() {
        let dir = std::env::temp_dir().join(format!("switcher-icons-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let cdn = Cdn(Default::default());
        let got = load(&cdn, Some(&dir), &[3150, 7]);
        assert_eq!(got.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [3150, 7]);
        assert_eq!(
            *cdn.0.lock().unwrap(),
            [
                "https://ddragon.leagueoflegends.com/api/versions.json",
                "https://ddragon.leagueoflegends.com/cdn/16.1.1/img/profileicon/3150.png",
                "https://ddragon.leagueoflegends.com/cdn/16.1.1/img/profileicon/7.png",
            ],
            "one version lookup for the batch"
        );
        let again = Cdn(Default::default());
        assert_eq!(load(&again, Some(&dir), &[3150, 7]), got);
        assert!(again.0.lock().unwrap().is_empty(), "the second time comes from the cache");
    }

    #[test]
    fn real_png_bytes_are_cached_and_reused() {
        let dir = std::env::temp_dir().join(format!("switcher-icons-cache-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = PNG.to_vec();
        png.extend_from_slice(b"pixels");
        std::fs::write(path(&dir, 7), &png).unwrap();
        let offline = Fake::new(&[]);
        assert_eq!(load(&offline, Some(&dir), &[7]), vec![(7, png)]);
        assert!(offline.paths().is_empty(), "a cached icon makes no request");
        assert!(load(&offline, Some(&dir), &[8]).is_empty(), "an icon that can't be had is left out");
    }

    #[test]
    fn a_bad_version_list_falls_back() {
        assert_eq!(version(&Fake::new(&["not json"])), FALLBACK_VERSION);
        assert_eq!(version(&Fake::new(&[r#"["../evil"]"#])), FALLBACK_VERSION);
        assert_eq!(version(&Fake::new(&[r#"["16.2.1"]"#])), "16.2.1");
    }
}
