//! Digital Asset Links: whether a website says an Android app is its own.
//!
//! A site lists its apps in `https://<site>/.well-known/assetlinks.json`,
//! each by package name and the SHA-256 fingerprint of its signing
//! certificate. Only an app the site lists may use the site's passkeys
//! (and, for autofill, be offered the site's logins): a look-alike app with
//! another package or another signing key gets nothing.
//!
//! The file is fetched from the site itself, over HTTPS, without
//! following redirects, and kept for an hour (a failed fetch for five
//! minutes), so asking again while the person picks is instant.

use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;

/// The largest file read; real ones are a few kilobytes.
const MAX_BODY: u64 = 256 * 1024;
/// How long a fetched file is kept.
const KEEP: Duration = Duration::from_secs(60 * 60);
/// How long a failed fetch is remembered, so it isn't retried at once.
const KEEP_FAILED: Duration = Duration::from_secs(5 * 60);

/// The relations that let an app sign in for the site: sharing sign-in
/// details, or opening all the site's links (which Android also accepts
/// for passkeys).
const RELATIONS: &[&str] = &[
    "delegate_permission/common.get_login_creds",
    "delegate_permission/common.handle_all_urls",
];

#[derive(Deserialize)]
struct Statement {
    #[serde(default)]
    relation: Vec<String>,
    target: Target,
}

#[derive(Deserialize)]
struct Target {
    namespace: String,
    #[serde(default)]
    package_name: Option<String>,
    #[serde(default)]
    sha256_cert_fingerprints: Vec<String>,
}

/// A fingerprint as the file writes it: "AB:CD:…", compared without the
/// colons and case.
fn plain(fingerprint: &str) -> String {
    fingerprint
        .chars()
        .filter(char::is_ascii_hexdigit)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Whether a file's contents list the app (`package`, signed with a key
/// whose SHA-256 fingerprint is `fingerprint`) with a sign-in relation.
#[must_use]
pub fn lists_app(body: &str, package: &str, fingerprint: &str) -> bool {
    let wanted = plain(fingerprint);
    if wanted.len() != 64 || package.is_empty() {
        return false;
    }
    let Ok(statements) = serde_json::from_str::<Vec<Statement>>(body) else {
        return false;
    };
    statements.iter().any(|s| {
        s.target.namespace == "android_app"
            && s.target.package_name.as_deref() == Some(package)
            && s.relation.iter().any(|r| RELATIONS.contains(&r.as_str()))
            && s.target
                .sha256_cert_fingerprints
                .iter()
                .any(|f| plain(f) == wanted)
    })
}

/// Whether `site` is a domain the file may be fetched from: a name under a
/// public suffix run by a registry, not an address or a bare suffix.
#[must_use]
pub fn fetchable(site: &str) -> bool {
    let site = site.trim_end_matches('.');
    !site.is_empty()
        && site.len() <= 253
        && site
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
        && site.parse::<std::net::IpAddr>().is_err()
        && psl::domain(site.as_bytes()).is_some_and(|d| d.suffix().typ() == Some(psl::Type::Icann))
}

type Cache = HashMap<String, (Instant, Option<String>)>;

fn cache() -> &'static Mutex<Cache> {
    static CACHE: std::sync::OnceLock<Mutex<Cache>> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The site's file, from the cache or fetched now; `None` if there is
/// none or it can't be reached.
fn file(site: &str) -> Option<String> {
    let now = Instant::now();
    if let Ok(cached) = cache().lock()
        && let Some((at, body)) = cached.get(site)
    {
        let keep = if body.is_some() { KEEP } else { KEEP_FAILED };
        if now.duration_since(*at) < keep {
            return body.clone();
        }
    }
    let body = fetch(site);
    if let Ok(mut cached) = cache().lock() {
        if cached.len() > 500 {
            cached.clear();
        }
        cached.insert(site.to_owned(), (now, body.clone()));
    }
    body
}

fn fetch(site: &str) -> Option<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(6)))
        .timeout_connect(Some(Duration::from_secs(4)))
        .user_agent(concat!("BlackBoxus/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let mut answer = agent
        .get(&format!("https://{site}/.well-known/assetlinks.json"))
        .call()
        .ok()?;
    let mut body = String::new();
    answer
        .body_mut()
        .as_reader()
        .take(MAX_BODY)
        .read_to_string(&mut body)
        .ok()?;
    Some(body)
}

/// Whether `site` lists the app as its own. Fetches the site's file (or
/// uses the copy from the last hour); `false` when it can't be checked.
#[must_use]
pub fn app_belongs_to(site: &str, package: &str, fingerprint: &str) -> bool {
    let site = site.trim_end_matches('.').to_ascii_lowercase();
    fetchable(&site) && file(&site).is_some_and(|body| lists_app(&body, package, fingerprint))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "14:6D:E9:83:C5:73:06:50:D8:EE:B9:95:2F:34:FC:64:16:A0:83:42:E6:1D:BE:A8:8A:04:96:B2:3F:CF:44:E5";

    fn file(relation: &str, package: &str, fp: &str) -> String {
        format!(
            r#"[{{"relation":["{relation}"],"target":{{"namespace":"android_app","package_name":"{package}","sha256_cert_fingerprints":["{fp}"]}}}}]"#
        )
    }

    #[test]
    fn an_app_the_site_lists_belongs_to_it() {
        let body = file(
            "delegate_permission/common.get_login_creds",
            "com.example.app",
            FP,
        );
        assert!(lists_app(&body, "com.example.app", FP));
        // The same fingerprint written without colons, in lower case.
        assert!(lists_app(
            &body,
            "com.example.app",
            &FP.replace(':', "").to_lowercase()
        ));
        let links = file(
            "delegate_permission/common.handle_all_urls",
            "com.example.app",
            FP,
        );
        assert!(lists_app(&links, "com.example.app", FP));
    }

    #[test]
    fn look_alike_apps_do_not() {
        let body = file(
            "delegate_permission/common.get_login_creds",
            "com.example.app",
            FP,
        );
        // Another package, or the same package signed with another key.
        assert!(!lists_app(&body, "com.example.app2", FP));
        let other = FP.replace("14:6D", "15:6D");
        assert!(!lists_app(&body, "com.example.app", &other));
        // A relation that has nothing to do with signing in.
        let unrelated = file(
            "delegate_permission/common.use_as_origin",
            "com.example.app",
            FP,
        );
        assert!(!lists_app(&unrelated, "com.example.app", FP));
        // Broken files and fingerprints.
        assert!(!lists_app("not json", "com.example.app", FP));
        assert!(!lists_app(&body, "com.example.app", "14:6D"));
        assert!(!lists_app(&body, "", FP));
    }

    #[test]
    fn only_real_sites_are_asked() {
        assert!(fetchable("github.com"));
        assert!(fetchable("accounts.google.co.uk"));
        assert!(!fetchable("com"));
        assert!(!fetchable("co.uk"));
        assert!(!fetchable("localhost"));
        assert!(!fetchable("192.168.1.1"));
        assert!(!fetchable("someone.github.io"));
        assert!(!fetchable("evil.com/path"));
        assert!(!fetchable("Example.com"));
        assert!(!fetchable(""));
    }
}
