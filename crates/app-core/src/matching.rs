//! Which saved logins belong to a page (spec section 14.5).
//!
//! A login matches a page on the same site: the same registrable domain
//! (the part a person or company registers, found with the Public Suffix
//! List), so `accounts.example.com` and `www.example.com` share logins but
//! `alice.github.io` and `mallory.github.io` do not. Addresses without a
//! registrable domain, such as IP addresses and `localhost`, must match
//! exactly, port included. A login saved for `https` is never offered to
//! an `http` page.

use url::{Host, Url};

/// Where a page or saved login is, for matching.
#[derive(Debug, PartialEq, Eq)]
struct Site {
    https: bool,
    host: String,
    port: Option<u16>,
    /// The registrable domain, if the host has one.
    domain: Option<String>,
}

/// Reads a page address. Only `https` and `http` pages can be filled. An
/// address without a scheme ("example.com/login", as iOS sometimes gives
/// it) is read as `https`, as a saved one is.
fn page_site(url: &str) -> Option<Site> {
    let url = url.trim();
    let parsed = Url::parse(url).ok().filter(Url::has_host).or_else(|| {
        (!url.contains("://"))
            .then(|| Url::parse(&format!("https://{url}")).ok())
            .flatten()
    })?;
    site(&parsed)
}

/// Reads an address saved in a login, which people often type without a
/// scheme.
fn saved_site(text: &str) -> Option<Site> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let url = Url::parse(text)
        .ok()
        .filter(|u| u.has_host())
        .or_else(|| Url::parse(&format!("https://{text}")).ok())?;
    site(&url)
}

fn site(url: &Url) -> Option<Site> {
    let https = match url.scheme() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let host = url.host()?;
    let domain = match &host {
        Host::Domain(name) => {
            let domain = psl::domain_str(name).map(str::to_owned);
            // A public suffix itself, like `co.uk` or `github.io`, is no
            // one's site. A single label like `localhost` is matched
            // exactly instead.
            if domain.is_none() && name.contains('.') {
                return None;
            }
            domain
        }
        Host::Ipv4(_) | Host::Ipv6(_) => None,
    };
    Some(Site {
        https,
        host: host.to_string(),
        port: url.port(),
        domain,
    })
}

/// Whether a login saved for `saved` may be offered on `page`.
pub fn matches(saved: &str, page: &str) -> bool {
    let (Some(saved), Some(page)) = (saved_site(saved), page_site(page)) else {
        return false;
    };
    if saved.https && !page.https {
        return false;
    }
    match (&saved.domain, &page.domain) {
        (Some(a), Some(b)) => a == b && (saved.port.is_none() || saved.port == page.port),
        _ => saved.host == page.host && saved.port == page.port,
    }
}

/// Whether a frame inside a page belongs to the same site as the page:
/// the same registrable domain, and https if the page is. A login is
/// filled into a frame only then, so another site can't embed a bank's
/// sign-in frame and have its login filled there.
#[must_use]
pub fn same_site(frame: &str, page: &str) -> bool {
    let (Some(frame), Some(page)) = (page_site(frame), page_site(page)) else {
        return false;
    };
    let same = match (&frame.domain, &page.domain) {
        (Some(f), Some(p)) => f == p,
        // IP addresses and local names: the very same host.
        _ => frame.host == page.host,
    };
    same && (frame.https || !page.https)
}

/// The address an Android app's login is saved under:
/// `androidapp://<package>?cert=<signing key's SHA-256, hex>`. Matched by
/// [`matches_app`], never by [`matches`]: an app is not a website.
pub const APP_SCHEME: &str = "androidapp";

/// A signing-key fingerprint as plain lowercase hex: "AB:CD:…" and "abcd…"
/// read the same; `None` unless it is a SHA-256 (64 hex digits).
fn plain_fingerprint(text: &str) -> Option<String> {
    let hex: String = text
        .chars()
        .filter(|c| *c != ':')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then_some(hex)
}

/// Whether a text is an Android package name ("com.example.app").
fn is_package(name: &str) -> bool {
    name.len() <= 255
        && name.contains('.')
        && name.split('.').all(|part| {
            part.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// The address to save an app's login under, with its signing key when
/// known; `None` if `package` is not a package name.
#[must_use]
pub fn app_address(package: &str, fingerprint: Option<&str>) -> Option<String> {
    if !is_package(package) {
        return None;
    }
    Some(match fingerprint.and_then(plain_fingerprint) {
        Some(cert) => format!("{APP_SCHEME}://{package}?cert={cert}"),
        None => format!("{APP_SCHEME}://{package}"),
    })
}

/// Whether a login saved under `saved` belongs to the app `package`,
/// signed with the key `fingerprint`. An address that names a signing
/// key only matches an app signed with that key, so another app given
/// the same package name (once the real one is uninstalled) gets nothing.
/// An address typed without one matches the package alone.
#[must_use]
pub fn matches_app(saved: &str, package: &str, fingerprint: Option<&str>) -> bool {
    let Ok(url) = Url::parse(saved.trim()) else {
        return false;
    };
    if url.scheme() != APP_SCHEME
        || !url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(package))
    {
        return false;
    }
    let wanted = url
        .query_pairs()
        .find(|(k, _)| k == "cert")
        .map(|(_, v)| plain_fingerprint(&v));
    match wanted {
        None => true,
        // A key we can't read matches nothing, rather than everything.
        Some(None) => false,
        Some(Some(cert)) => fingerprint
            .and_then(plain_fingerprint)
            .is_some_and(|f| f == cert),
    }
}

/// The origin of a page (`scheme://host:port`), which the extension checks
/// before filling, or `None` if it cannot be filled.
pub fn fillable_origin(page: &str) -> Option<String> {
    let url = Url::parse(page).ok()?;
    page_site(page)?;
    Some(url.origin().ascii_serialization())
}

/// The name part of a registrable domain ("github" in "github.com"),
/// with letters other sites swap in to look the same made plain:
/// 0→o, 1→l, 3→e, 5→s, rn→m, vv→w.
fn skeleton(label: &str) -> String {
    label
        .replace("rn", "m")
        .replace("vv", "w")
        .chars()
        .map(|c| match c {
            '0' => 'o',
            '1' | 'i' => 'l',
            '3' => 'e',
            '5' => 's',
            other => other,
        })
        .collect()
}

/// The number of single-letter changes between two names, a swap of
/// two neighbouring letters counting as one ("githbu" is one from
/// "github"); anything past `limit` is reported as `limit + 1`.
fn distance(a: &str, b: &str, limit: usize) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let over = limit.saturating_add(1);
    if a.len().abs_diff(b.len()) > limit {
        return over;
    }
    // Three rows of the usual table: two back, the last one, this one.
    let mut older: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut row = Vec::with_capacity(last.len());
        row.push(i.saturating_add(1));
        for (j, cb) in b.iter().enumerate() {
            let up = last.get(j.saturating_add(1)).copied().unwrap_or(over);
            let left = row.last().copied().unwrap_or(over);
            let diagonal = last.get(j).copied().unwrap_or(over);
            let mut best = up
                .saturating_add(1)
                .min(left.saturating_add(1))
                .min(diagonal.saturating_add(usize::from(ca != cb)));
            let swapped = i
                .checked_sub(1)
                .zip(j.checked_sub(1))
                .filter(|&(pi, pj)| a.get(pi) == Some(cb) && b.get(pj) == Some(ca));
            if let Some((_, pj)) = swapped {
                best = best.min(older.get(pj).copied().unwrap_or(over).saturating_add(1));
            }
            row.push(best);
        }
        older = std::mem::replace(&mut last, row);
    }
    last.last().copied().unwrap_or(over).min(over)
}

/// When `page` is not one of the saved sites but looks like one, that
/// site: a misspelling (githbu.com), swapped look-alike letters
/// (g1thub.com), the name dressed up (github-login.com,
/// secure-github.net), or the whole name used as a subdomain
/// (github.com.example.net). `None` for the saved sites themselves and
/// for sites that look nothing like them.
#[must_use]
pub fn looks_like<'a>(page: &str, saved: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let page = page_site(page)?;
    let page_domain = page.domain.as_deref()?;
    let page_name = page_domain.split('.').next()?;
    let mut found = None;
    for text in saved {
        let Some(site) = saved_site(text) else {
            continue;
        };
        let Some(domain) = site.domain.as_deref() else {
            continue;
        };
        if domain == page_domain {
            // The page is a saved site: nothing looks like anything.
            return None;
        }
        let Some(name) = domain.split('.').next() else {
            continue;
        };
        if name.len() < 4 || found.is_some() {
            continue;
        }
        let limit = if name.len() >= 8 { 2 } else { 1 };
        let alike = page.host.starts_with(&format!("{domain}."))
            || skeleton(page_name) == skeleton(name)
            || distance(page_name, name, limit) <= limit
            || page_name.split('-').any(|part| part == name);
        if alike {
            found = Some(domain.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_alike_sites_are_spotted() {
        let saved = [
            "https://github.com/login",
            "https://www.paypal.com",
            "https://bank.example",
        ];
        let like = |page: &str| looks_like(page, saved);
        assert_eq!(like("https://githbu.com").as_deref(), Some("github.com"));
        assert_eq!(like("https://g1thub.com").as_deref(), Some("github.com"));
        assert_eq!(like("https://paypa1.com").as_deref(), Some("paypal.com"));
        assert_eq!(
            like("https://github-login.com").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            like("https://secure-paypal.net").as_deref(),
            Some("paypal.com")
        );
        assert_eq!(
            like("https://github.com.example.net").as_deref(),
            Some("github.com")
        );
        // The saved sites themselves, and sites unlike them.
        assert_eq!(like("https://gist.github.com"), None);
        assert_eq!(like("https://www.paypal.com"), None);
        assert_eq!(like("https://wikipedia.org"), None);
        assert_eq!(like("https://gitlab.com"), None);
        assert_eq!(like("not a page"), None);
        // Short names are left alone: too many real sites are one letter apart.
        assert_eq!(looks_like("https://ibm.com", ["https://ibn.com"]), None);
    }

    #[test]
    fn same_site_matches() {
        assert!(matches(
            "https://example.com",
            "https://www.example.com/login"
        ));
        assert!(matches("example.com", "https://accounts.example.com/"));
        assert!(matches("www.example.com/signin", "https://example.com"));
        assert!(matches("http://example.com", "https://example.com"));
        assert!(matches(
            "https://shop.example.co.uk",
            "https://example.co.uk"
        ));
    }

    #[test]
    fn other_sites_do_not() {
        assert!(!matches("https://example.com", "https://example.org"));
        assert!(!matches(
            "https://example.com",
            "https://example.com.evil.net"
        ));
        assert!(!matches("https://example.com", "https://notexample.com"));
        // Different registrations under a shared suffix are different sites.
        assert!(!matches(
            "https://alice.github.io",
            "https://mallory.github.io"
        ));
        assert!(!matches("https://a.blogspot.com", "https://b.blogspot.com"));
        assert!(!matches("https://co.uk", "https://co.uk"));
    }

    #[test]
    fn pages_without_a_scheme() {
        assert!(matches("https://example.com", "example.com"));
        assert!(matches("https://example.com", "www.example.com/login"));
        assert!(!matches("https://example.com", "example.org"));
        // Something else with a scheme isn't read as a web page.
        assert!(!matches("https://example.com", "ftp://example.com"));
    }

    #[test]
    fn no_downgrade_to_http() {
        assert!(!matches("https://example.com", "http://example.com"));
        assert!(matches("http://example.com", "http://example.com"));
    }

    #[test]
    fn addresses_without_a_domain_match_exactly() {
        assert!(matches("http://192.168.1.1", "http://192.168.1.1/admin"));
        assert!(!matches("http://192.168.1.1", "http://192.168.1.2"));
        assert!(!matches("http://192.168.1.1:8080", "http://192.168.1.1"));
        assert!(matches("http://localhost:3000", "http://localhost:3000/x"));
        assert!(!matches("http://localhost:3000", "http://localhost:3001"));
        assert!(matches("http://[::1]:8080", "http://[::1]:8080/"));
    }

    #[test]
    fn ports_when_saved() {
        assert!(matches(
            "https://example.com:8443",
            "https://example.com:8443/"
        ));
        assert!(!matches("https://example.com:8443", "https://example.com/"));
        assert!(matches("https://example.com", "https://example.com:8443/"));
    }

    #[test]
    fn only_web_pages() {
        assert!(!matches("example.com", "file:///C:/example.com"));
        assert!(!matches("example.com", "chrome://settings"));
        assert!(!matches("javascript:alert(1)", "https://example.com"));
        assert!(!matches("", "https://example.com"));
        assert!(!matches("example.com", "not a url"));
    }

    #[test]
    fn international_names() {
        assert!(matches(
            "https://bücher.example",
            "https://xn--bcher-kva.example/"
        ));
    }

    #[test]
    fn origins() {
        assert_eq!(
            fillable_origin("https://www.example.com/login?x=1").as_deref(),
            Some("https://www.example.com")
        );
        assert_eq!(
            fillable_origin("http://localhost:3000/").as_deref(),
            Some("http://localhost:3000")
        );
        assert_eq!(fillable_origin("file:///tmp/x"), None);
    }

    const CERT: &str = "AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89:AB:CD:EF:01:23:45:67:89";

    #[test]
    fn app_logins() {
        let saved = app_address("com.example.app", Some(CERT)).unwrap();
        assert_eq!(
            saved,
            "androidapp://com.example.app?cert=abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"
        );
        assert!(matches_app(&saved, "com.example.app", Some(CERT)));
        // Another key, no key, or another app: nothing.
        assert!(!matches_app(
            &saved,
            "com.example.app",
            Some(&CERT.replace("AB", "00"))
        ));
        assert!(!matches_app(&saved, "com.example.app", None));
        assert!(!matches_app(&saved, "com.example.other", Some(CERT)));
        // Typed without a key: the package alone.
        assert!(matches_app(
            "androidapp://com.example.app",
            "com.example.app",
            None
        ));
        // A bad key matches nothing.
        assert!(!matches_app(
            "androidapp://com.example.app?cert=xyz",
            "com.example.app",
            Some(CERT)
        ));
        // Never a website, and websites never an app.
        assert!(!matches(&saved, "https://com.example.app"));
        assert!(!matches_app("https://example.com", "com.example.app", None));
        assert_eq!(app_address("not a package", None), None);
        assert_eq!(
            app_address("com.example.app", Some("short")).as_deref(),
            Some("androidapp://com.example.app")
        );
    }

    #[test]
    fn frames_of_the_same_site() {
        assert!(same_site(
            "https://login.bank.example/frame",
            "https://www.bank.example/"
        ));
        assert!(same_site(
            "https://bank.example/a",
            "https://bank.example/b"
        ));
        // Another site embedding the bank's frame gets nothing.
        assert!(!same_site(
            "https://login.bank.example/",
            "https://evil.example/"
        ));
        // An insecure frame in a secure page doesn't count.
        assert!(!same_site(
            "http://login.bank.example/",
            "https://bank.example/"
        ));
        assert!(same_site(
            "https://login.bank.example/",
            "http://bank.example/"
        ));
        // IP addresses: the very same host.
        assert!(same_site("https://10.0.0.1/a", "https://10.0.0.1/b"));
        assert!(!same_site("https://10.0.0.2/", "https://10.0.0.1/"));
        assert!(!same_site("file:///x", "https://bank.example/"));
    }
}
