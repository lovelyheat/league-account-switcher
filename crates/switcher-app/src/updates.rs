//! The manual GitHub release check. Nothing here runs unless the
//! person presses Check for updates. Links are built from the repository and the escaped tag, never
//! taken from the response.

use std::io::Read;
use std::time::Duration;

use rune::rune_json::{self, Value};
use rune_update::transport::{HttpRequest, Transport, TransportError};

const API: &str = "https://api.github.com/repos/lovelyheat/league-account-switcher";
const WEB: &str = "https://github.com/lovelyheat/league-account-switcher";
const PACKAGE: &str = "LeagueAccountSwitcher-win-x64.zip";
const TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BODY: u64 = 4 << 20;

const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const IDLE: &str = "Checks GitHub Releases only when you click.";
pub const CHECKING: &str = "Checking GitHub Releases…";

/// The commit this binary was built from, when the build knew it.
pub fn build_commit() -> Option<&'static str> {
    Some(env!("SWITCHER_BUILD_COMMIT")).filter(|c| is_sha(c))
}

pub fn build_label(commit: Option<&str>) -> String {
    commit.map_or_else(|| format!("Version {VERSION}"), |c| format!("Version {VERSION} · build {}", &c[..8]))
}

/// Headless runs reach no network.
pub struct Unreachable;

impl Transport for Unreachable {
    fn get(&self, _: &HttpRequest) -> Result<rune_update::transport::HttpResponse, TransportError> {
        Err(TransportError::Policy("Headless runs don't reach the network.".into()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateResult {
    pub message: String,
    pub release_page: Option<String>,
    pub download: Option<String>,
}

impl UpdateResult {
    pub fn new(message: impl Into<String>) -> UpdateResult {
        UpdateResult { message: message.into(), release_page: None, download: None }
    }

    fn page(message: impl Into<String>, page: &str) -> UpdateResult {
        UpdateResult { release_page: Some(page.into()), ..UpdateResult::new(message) }
    }
}

/// Whether `url` is one of this repository's release pages or downloads, the only links the
/// settings page opens.
pub fn is_release_link(url: &str) -> bool {
    let releases = format!("{WEB}/releases/");
    url.strip_prefix(&releases).is_some_and(|rest| {
        (rest.starts_with("tag/") || rest.starts_with("download/"))
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._~%/".contains(&b))
            && !rest.split('/').any(|part| part.is_empty() || part == "." || part == "..")
    })
}

fn is_sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `Uri.EscapeDataString`: everything but RFC 3986's unreserved characters, percent-encoded.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

enum Failure {
    Timeout,
    Limited,
    Network,
    Malformed,
}

fn get(transport: &dyn Transport, path: &str) -> Result<Option<Value>, Failure> {
    let request = HttpRequest {
        url: format!("{API}/{path}"),
        headers: vec![
            ("User-Agent".into(), "LeagueAccountSwitcher/1.0".into()),
            ("Accept".into(), "application/vnd.github+json".into()),
        ],
        timeout: Some(TIMEOUT),
    };
    let response = transport.get(&request).map_err(|e| match e {
        TransportError::Network(m) | TransportError::Io(m) if m.to_ascii_lowercase().contains("timed out") => {
            Failure::Timeout
        }
        _ => Failure::Network,
    })?;
    match response.status {
        404 => return Ok(None),
        403 | 429 => return Err(Failure::Limited),
        200..=299 => {}
        _ => return Err(Failure::Network),
    }
    let mut body = Vec::new();
    response.body.take(MAX_BODY).read_to_end(&mut body).map_err(|_| Failure::Network)?;
    let text = std::str::from_utf8(&body).map_err(|_| Failure::Malformed)?;
    rune_json::parse_owned(text).map(Some).map_err(|_| Failure::Malformed)
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a Value, Failure> {
    value.get(key).ok_or(Failure::Malformed)
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, Failure> {
    field(value, key)?.as_str().ok_or(Failure::Malformed)
}

/// Compares the latest stable release's tag commit with `current`, as the Windows app does.
pub fn check(transport: &dyn Transport, current: Option<&str>) -> UpdateResult {
    compare(transport, current).unwrap_or_else(|failure| {
        UpdateResult::new(match failure {
            Failure::Timeout => "GitHub timed out. Try again later.",
            Failure::Limited => "GitHub limited this request. Try again later.",
            Failure::Network => "Couldn't reach GitHub. Check your connection and try again.",
            Failure::Malformed => "Couldn't read the release information from GitHub.",
        })
    })
}

fn compare(transport: &dyn Transport, current: Option<&str>) -> Result<UpdateResult, Failure> {
    let Some(release) = get(transport, "releases/latest")? else {
        return Ok(UpdateResult::new("No stable releases have been published yet."));
    };
    let tag = string(&release, "tag_name")?;
    if tag.trim().is_empty() || tag == "." || tag == ".." {
        return Err(Failure::Malformed);
    }
    let escaped = escape(tag);
    let page = format!("{WEB}/releases/tag/{escaped}");
    let Some(current) = current.filter(|c| is_sha(c)) else {
        return Ok(UpdateResult::page(
            format!("Latest release: {tag}. This build has no commit ID to compare."),
            &page,
        ));
    };

    let reference = escape(&format!("refs/tags/{tag}"));
    let commits = get(transport, &format!("commits?sha={reference}&per_page=1"))?;
    let first = match &commits {
        Some(list) => list.as_array().ok_or(Failure::Malformed)?.first(),
        None => None,
    };
    let Some(first) = first else {
        return Ok(UpdateResult::page(format!("Couldn't resolve the commit for {tag}."), &page));
    };
    let sha = string(first, "sha")?;
    if !is_sha(sha) {
        return Err(Failure::Malformed);
    }

    let label = format!("{tag} ({})", &sha[..8]);
    if sha.eq_ignore_ascii_case(current) {
        return Ok(UpdateResult::new(format!("You're up to date. Latest release: {label}.")));
    }
    let comparison = get(transport, &format!("compare/{current}...{sha}?per_page=1"))?;
    let status = comparison.as_ref().map(|c| string(c, "status")).transpose()?;
    Ok(match status {
        Some("ahead") => {
            let uploaded = release.get("assets").and_then(Value::as_array).is_some_and(|assets| {
                assets.iter().any(|a| {
                    a.get("name").and_then(Value::as_str) == Some(PACKAGE)
                        && a.get("state").and_then(Value::as_str) == Some("uploaded")
                })
            });
            UpdateResult {
                message: format!("Update available: {label}."),
                release_page: Some(page),
                download: uploaded.then(|| format!("{WEB}/releases/download/{escaped}/{PACKAGE}")),
            }
        }
        Some("behind") => UpdateResult::new(format!("This build is ahead of {label}.")),
        Some("diverged") => {
            UpdateResult::page(format!("This build and {label} have different commit histories."), &page)
        }
        _ => UpdateResult::page(format!("GitHub couldn't compare this build with {label}."), &page),
    })
}

#[cfg(test)]
pub mod fake {
    use std::io::Cursor;
    use std::sync::Mutex;

    use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError};

    /// Answers each request with the next reply: a status code like `"404"`, `"timeout"`, or a body.
    pub struct GitHub {
        replies: Vec<&'static str>,
        pub requests: Mutex<Vec<HttpRequest>>,
    }

    impl GitHub {
        pub fn new(replies: &[&'static str]) -> GitHub {
            GitHub { replies: replies.to_vec(), requests: Mutex::default() }
        }

        pub fn paths(&self) -> Vec<String> {
            let requests = self.requests.lock().unwrap();
            requests.iter().map(|r| r.url.trim_start_matches(super::API).to_owned()).collect()
        }
    }

    impl Transport for GitHub {
        fn get(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
            let mut requests = self.requests.lock().unwrap();
            let reply = self.replies.get(requests.len()).copied().unwrap_or("500");
            requests.push(req.clone());
            if reply == "timeout" {
                return Err(TransportError::Network("operation timed out".into()));
            }
            let status = reply.parse().unwrap_or(200);
            Ok(HttpResponse { status, headers: Vec::new(), body: Box::new(Cursor::new(reply.as_bytes().to_vec())) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::GitHub;
    use super::*;

    const CURRENT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const LATEST: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const RELEASE: &str = r#"{"tag_name":"v2.0","target_commitish":"master","assets":[
        {"name":"LeagueAccountSwitcher-win-x64.zip","state":"uploaded","browser_download_url":"https://example.org/untrusted"}]}"#;
    const COMMIT_LATEST: &str = r#"[{"sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}]"#;
    const COMMIT_CURRENT: &str = r#"[{"sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}]"#;

    #[test]
    fn the_same_commit_is_up_to_date_after_two_requests() {
        let github = GitHub::new(&[RELEASE, COMMIT_CURRENT]);
        let result = check(&github, Some(&CURRENT.to_ascii_uppercase()));
        assert_eq!(result.message, "You're up to date. Latest release: v2.0 (aaaaaaaa).");
        assert_eq!(result.download, None);
        assert_eq!(github.paths(), ["/releases/latest", "/commits?sha=refs%2Ftags%2Fv2.0&per_page=1"]);
        let requests = github.requests.lock().unwrap();
        for r in requests.iter() {
            assert!(r.url.starts_with("https://api.github.com/repos/lovelyheat/league-account-switcher/"));
            assert!(r.headers.iter().any(|(k, v)| k == "User-Agent" && !v.is_empty()));
            assert!(!r.headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("authorization")));
        }
    }

    #[test]
    fn only_a_newer_release_offers_a_download() {
        for (status, message) in [
            (r#"{"status":"ahead"}"#, "Update available: v2.0 (bbbbbbbb)."),
            (r#"{"status":"behind"}"#, "This build is ahead of v2.0 (bbbbbbbb)."),
            (r#"{"status":"diverged"}"#, "This build and v2.0 (bbbbbbbb) have different commit histories."),
            ("404", "GitHub couldn't compare this build with v2.0 (bbbbbbbb)."),
        ] {
            let github = GitHub::new(&[RELEASE, COMMIT_LATEST, status]);
            let result = check(&github, Some(CURRENT));
            assert_eq!(github.paths()[2], format!("/compare/{CURRENT}...{LATEST}?per_page=1"));
            assert_eq!(result.message, message);
            let ahead = status.contains("ahead");
            assert_eq!(
                result.download.as_deref(),
                ahead.then_some(
                    "https://github.com/lovelyheat/league-account-switcher/releases/download/v2.0/LeagueAccountSwitcher-win-x64.zip"
                )
            );
            assert_eq!(result.release_page.is_some(), !status.contains("behind"));
            for link in result.release_page.iter().chain(&result.download) {
                assert!(is_release_link(link), "{link}");
            }
        }
    }

    #[test]
    fn a_missing_package_still_offers_the_escaped_release_page() {
        let github = GitHub::new(&[r#"{"tag_name":"stable/v2"}"#, COMMIT_LATEST, r#"{"status":"ahead"}"#]);
        let result = check(&github, Some(CURRENT));
        assert_eq!(result.message, "Update available: stable/v2 (bbbbbbbb).");
        assert_eq!(result.download, None);
        assert_eq!(
            result.release_page.as_deref(),
            Some("https://github.com/lovelyheat/league-account-switcher/releases/tag/stable%2Fv2")
        );
    }

    #[test]
    fn no_release_and_errors_never_report_an_update() {
        for (reply, message) in [
            ("404", "No stable releases"),
            ("403", "limited"),
            ("429", "limited"),
            ("500", "connection"),
            ("timeout", "timed out"),
            ("{}", "Couldn't read"),
            ("not json", "Couldn't read"),
            (r#"{"tag_name":".."}"#, "Couldn't read"),
        ] {
            let result = check(&GitHub::new(&[reply]), Some(CURRENT));
            assert!(result.message.contains(message), "{reply}: {}", result.message);
            assert_eq!(result.download, None);
        }
    }

    #[test]
    fn an_unknown_build_does_not_guess_at_commit_order() {
        let github = GitHub::new(&[RELEASE]);
        let result = check(&github, None);
        assert!(result.message.contains("no commit ID"));
        assert_eq!(result.download, None);
        assert!(result.release_page.is_some());
        assert_eq!(github.paths().len(), 1);
        assert_eq!(check(&GitHub::new(&[RELEASE]), Some("abc")).message, result.message);
    }

    #[test]
    fn an_unresolved_tag_keeps_the_release_page() {
        let result = check(&GitHub::new(&[RELEASE, "[]"]), Some(CURRENT));
        assert_eq!(result.message, "Couldn't resolve the commit for v2.0.");
        assert!(result.release_page.is_some());
    }

    #[test]
    fn only_this_repositorys_release_links_open() {
        assert!(is_release_link("https://github.com/lovelyheat/league-account-switcher/releases/tag/v1.2"));
        for bad in [
            "https://github.com/lovelyheat/league-account-switcher/releases/tag/v1?x=\"",
            "https://example.org/untrusted",
            "http://github.com/lovelyheat/league-account-switcher/releases/tag/v1",
            "https://github.com/lovelyheat/league-account-switcher/releases/../../evil",
            "https://github.com/lovelyheat/league-account-switcher/releases/tag/../../../evil",
            "https://github.com/lovelyheat/league-account-switcher.evil/releases/tag/v1",
        ] {
            assert!(!is_release_link(bad), "{bad}");
        }
    }

    #[test]
    fn the_build_label_shows_a_short_commit() {
        assert_eq!(build_label(Some(CURRENT)), format!("Version {VERSION} · build aaaaaaaa"));
        assert_eq!(build_label(None), format!("Version {VERSION}"));
    }
}
