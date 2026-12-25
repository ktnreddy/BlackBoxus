//! The Security tab's check: which saved logins have weak, reused or
//! leaked passwords, and advice: sites that offer one-time codes, sites
//! saved without https, and cards about to expire. It runs entirely on this device. The
//! passwords stay in Rust; the window only gets which items need fixing.

use std::collections::HashMap;

use serde::Serialize;
use sha2::{Digest, Sha256};
use url::{Host, Url};
use vault_core::{FieldKind, ItemType};
use zeroize::Zeroizing;

use crate::breach::Outcome;
use crate::error::AppError;
use crate::state::Session;

/// At most this many different passwords are checked for leaks in one go,
/// so a huge vault doesn't send thousands of requests.
const MAX_LEAK_CHECKS: usize = 1000;

/// One login's password, copied out of the vaults for checking.
pub struct Login {
    vault: String,
    vault_name: String,
    item: String,
    title: String,
    subtitle: String,
    password: Zeroizing<String>,
    /// The website's host name, if it has one.
    site: Option<String>,
    /// It already has a one-time code.
    has_code: bool,
    /// When its password should be changed by, `YYYY-MM-DD`.
    expires: Option<String>,
    /// The host of a website saved as `http` ([`insecure_host`]).
    insecure: Option<String>,
}

/// When one card, passport or the like runs out, copied out of the vaults
/// for checking.
pub struct Card {
    vault: String,
    vault_name: String,
    item: String,
    title: String,
    /// `YYYY-MM`; a card works to the end of that month.
    month: String,
    /// The day, `YYYY-MM-DD`, for anything but a card.
    date: Option<String>,
}

/// Cards that stop working within this many days are listed.
const CARD_SOON_DAYS: u64 = 60;

/// Logins whose change-by date is this close are listed as due.
const DUE_SOON_DAYS: u64 = 30;

/// The date `ms` after 1970 in UTC, as `YYYY-MM-DD`.
#[must_use]
pub fn date_of(ms: u64) -> String {
    const fn leap(year: u64) -> bool {
        (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
    }
    let mut days = ms / 86_400_000;
    let mut year = 1970_u64;
    loop {
        let length = if leap(year) { 366 } else { 365 };
        if days < length {
            break;
        }
        days = days.saturating_sub(length);
        year = year.saturating_add(1);
    }
    let february = if leap(year) { 29 } else { 28 };
    let mut month = 1_u64;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days = days.saturating_sub(length);
        month = month.saturating_add(1);
    }
    format!("{year:04}-{month:02}-{:02}", days.saturating_add(1))
}

/// Websites that offer one-time codes, from the 2FA Directory (see
/// totp_sites.LICENSE). Kept in the app so no lookup leaves the device.
const TOTP_SITES: &str = include_str!("totp_sites.txt");

/// Whether `host` (or a domain it belongs to) offers one-time codes.
pub fn offers_codes(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let mut part = host.as_str();
    loop {
        if TOTP_SITES.lines().any(|d| d == part) {
            return true;
        }
        match part.split_once('.') {
            // Stop before a bare suffix like "com" or "co.uk".
            Some((_, rest)) if rest.contains('.') => part = rest,
            _ => return false,
        }
    }
}

/// The host of `url` if it is a website reached without encryption, where
/// anyone on the network can read a password as it is sent. Addresses in
/// the home network (a router's page) are left out: few offer https.
fn insecure_host(url: &str) -> Option<String> {
    let url = Url::parse(url.trim())
        .ok()
        .filter(|u| u.scheme() == "http")?;
    match url.host()? {
        Host::Domain(name) => {
            let name = name.trim_end_matches('.');
            let home = ["localhost", "local", "lan", "home", "internal", "arpa"];
            let last = name.rsplit('.').next().unwrap_or_default();
            (name.contains('.') && !home.contains(&last)).then(|| name.to_owned())
        }
        Host::Ipv4(ip) => {
            (!ip.is_private() && !ip.is_loopback() && !ip.is_link_local()).then(|| ip.to_string())
        }
        Host::Ipv6(ip) => {
            (!ip.is_loopback() && !ip.is_unique_local() && !ip.is_unicast_link_local())
                .then(|| ip.to_string())
        }
    }
}

/// A login with advice about its website: it offers one-time codes the
/// login doesn't have yet, or it is saved without https.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SiteAdvice {
    /// The vault's ID.
    pub vault: String,
    /// The vault's name.
    pub vault_name: String,
    /// The item's ID.
    pub item: String,
    /// The item's title.
    pub title: String,
    /// What the item list shows under the title.
    pub subtitle: String,
    /// The website's host name.
    pub site: String,
}

/// What is wrong with one login, if anything.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Finding {
    /// The vault's ID.
    pub vault: String,
    /// The vault's name.
    pub vault_name: String,
    /// The item's ID.
    pub item: String,
    /// The item's title.
    pub title: String,
    /// What the item list shows under the title.
    pub subtitle: String,
    /// Short or easy to guess.
    pub weak: bool,
    /// How many other logins use the same password.
    pub reused: usize,
    /// How many times it appears in known breaches, if checked and found.
    pub leaked: Option<u64>,
    /// Its change-by date, if that has come (`overdue`) or is within 30
    /// days.
    pub due: Option<String>,
    /// The change-by date has come.
    pub overdue: bool,
}

/// A card that has expired or soon will.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct CardDue {
    /// The vault's ID.
    pub vault: String,
    /// The vault's name.
    pub vault_name: String,
    /// The item's ID.
    pub item: String,
    /// The item's title.
    pub title: String,
    /// The last month it works, `YYYY-MM`.
    pub month: String,
    /// The day it runs out, `YYYY-MM-DD`, for anything but a card: a
    /// passport, a warranty.
    pub date: Option<String>,
    /// That month, or day, is over.
    pub expired: bool,
}

/// The result of a check.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    /// Logins with a password.
    pub logins: usize,
    /// Only the logins that need attention, worst first.
    pub findings: Vec<Finding>,
    /// Whether the leak check ran (it needs a connection).
    pub leaks_checked: bool,
    /// 0 to 100: the share of logins with nothing wrong.
    pub score: u8,
    /// Logins that could add a one-time code (advice; not in the score).
    pub two_step: Vec<SiteAdvice>,
    /// Logins whose website is saved without https (advice).
    pub insecure: Vec<SiteAdvice>,
    /// Cards and documents that have run out or soon will, soonest first
    /// (advice).
    pub cards: Vec<CardDue>,
}

/// Copies every login's password out of the open vaults.
pub fn collect(session: &Session) -> Vec<Login> {
    let mut logins = Vec::new();
    for vault in session.vaults.summaries(&session.unlocked) {
        let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
            continue;
        };
        let Ok(items) = session.vaults.items(&id) else {
            continue;
        };
        for (item_id, item) in items {
            // Trashed and archived items aren't counted.
            if !item.is_active() {
                continue;
            }
            let Some(password) = item
                .fields
                .iter()
                .find(|f| f.kind == FieldKind::Password && !f.value.is_empty())
            else {
                continue;
            };
            let summary = crate::items::summary(&item_id, &item);
            logins.push(Login {
                vault: vault.id.clone(),
                vault_name: vault.name.clone(),
                item: summary.id,
                title: summary.title,
                subtitle: summary.subtitle,
                password: Zeroizing::new(password.value.as_str().to_owned()),
                site: summary.site,
                has_code: summary.has_code,
                expires: item.expires().map(str::to_owned),
                insecure: item
                    .fields
                    .iter()
                    .filter(|f| f.kind == FieldKind::Url)
                    .find_map(|f| insecure_host(&f.value)),
            });
        }
    }
    logins
}

/// Copies when each card, and anything else with a date but a login, in
/// the open vaults runs out; nothing else of it.
pub fn collect_cards(session: &Session) -> Vec<Card> {
    let mut cards = Vec::new();
    for vault in session.vaults.summaries(&session.unlocked) {
        let Some(id) = wire::unb64_array(&vault.id).map(vault_core::VaultId::from_bytes) else {
            continue;
        };
        let Ok(items) = session.vaults.items(&id) else {
            continue;
        };
        for (item_id, item) in items {
            if !item.is_active() {
                continue;
            }
            let on_card = item
                .fields
                .iter()
                .find(|f| f.kind == FieldKind::CardExpiry)
                .and_then(|f| crate::autofill::expiry_parts(&f.value))
                .map(|(month, year)| format!("{year}-{month}"));
            // A login's date is for its password (`collect`).
            let date = item
                .expires()
                .filter(|_| on_card.is_none() && item.item_type != ItemType::Login)
                .map(str::to_owned);
            let Some(month) = on_card.or_else(|| Some(date.as_ref()?.get(..7)?.to_owned())) else {
                continue;
            };
            let summary = crate::items::summary(&item_id, &item);
            cards.push(Card {
                vault: vault.id.clone(),
                vault_name: vault.name.clone(),
                item: summary.id,
                title: summary.title,
                month,
                date,
            });
        }
    }
    cards
}

/// The cards that have expired at `now_ms` or will within
/// [`CARD_SOON_DAYS`], soonest first.
pub fn cards_due(cards: Vec<Card>, now_ms: u64) -> Vec<CardDue> {
    let month_of = |ms: u64| date_of(ms).chars().take(7).collect::<String>();
    let this = month_of(now_ms);
    let soon = month_of(now_ms.saturating_add(CARD_SOON_DAYS.saturating_mul(86_400_000)));
    let today = date_of(now_ms);
    let last = date_of(now_ms.saturating_add(CARD_SOON_DAYS.saturating_mul(86_400_000)));
    let mut due: Vec<CardDue> = cards
        .into_iter()
        .filter(|c| match &c.date {
            Some(day) => *day <= last,
            None => c.month < soon || c.month == this,
        })
        .map(|c| CardDue {
            expired: c.date.as_ref().map_or(c.month < this, |day| *day < today),
            vault: c.vault,
            vault_name: c.vault_name,
            item: c.item,
            title: c.title,
            month: c.month,
            date: c.date,
        })
        .collect();
    due.sort_by_cached_key(|c| {
        (
            c.date.clone().unwrap_or_else(|| format!("{}-31", c.month)),
            c.title.to_lowercase(),
        )
    });
    due
}

/// Checks `logins` at `now_ms`. `leaks` is asked about each different
/// password, if given; the real one sends 5 characters of its SHA-1 hash.
pub fn analyse(logins: &[Login], leaks: Option<&dyn Fn(&str) -> Outcome>, now_ms: u64) -> Health {
    let today = date_of(now_ms);
    let soon = date_of(now_ms.saturating_add(DUE_SOON_DAYS.saturating_mul(86_400_000)));
    // Group by a hash of the password, so equal passwords are counted
    // without keeping a second copy of each.
    let mut groups: HashMap<[u8; 32], usize> = HashMap::new();
    let keys: Vec<[u8; 32]> = logins
        .iter()
        .map(|l| Sha256::digest(l.password.as_bytes()).into())
        .collect();
    for key in &keys {
        let count = groups.entry(*key).or_default();
        *count = count.saturating_add(1);
    }

    let mut leaked: HashMap<[u8; 32], Option<u64>> = HashMap::new();
    let mut leaks_checked = false;
    if let Some(check) = leaks {
        leaks_checked = true;
        for (login, key) in logins.iter().zip(&keys) {
            if leaked.contains_key(key) {
                continue;
            }
            if leaked.len() >= MAX_LEAK_CHECKS {
                break;
            }
            match check(&login.password) {
                Outcome::Breached(n) => {
                    leaked.insert(*key, Some(n));
                }
                Outcome::NotFound => {
                    leaked.insert(*key, None);
                }
                Outcome::Unknown => {
                    // Offline or the service is down: say so rather than
                    // report everything as safe.
                    leaks_checked = false;
                    break;
                }
            }
        }
    }

    let mut findings: Vec<Finding> = logins
        .iter()
        .zip(&keys)
        .filter_map(|(login, key)| {
            let weak = crate::strength::rate(&login.password, &[&login.title]).score < 3;
            let reused = groups.get(key).copied().unwrap_or(1).saturating_sub(1);
            let leaked = if leaks_checked {
                leaked.get(key).copied().flatten()
            } else {
                None
            };
            let due = login.expires.clone().filter(|d| *d <= soon);
            let overdue = due.as_ref().is_some_and(|d| *d <= today);
            (weak || reused > 0 || leaked.is_some() || due.is_some()).then(|| Finding {
                vault: login.vault.clone(),
                vault_name: login.vault_name.clone(),
                item: login.item.clone(),
                title: login.title.clone(),
                subtitle: login.subtitle.clone(),
                weak,
                reused,
                leaked,
                due,
                overdue,
            })
        })
        .collect();
    findings.sort_by_key(|f| {
        (
            f.leaked.is_none(),
            !f.overdue,
            f.reused == 0,
            !f.weak,
            f.title.to_lowercase(),
        )
    });

    let total = logins.len();
    // A change-by date that hasn't come yet is a reminder, not a problem.
    let problems = findings
        .iter()
        .filter(|f| f.weak || f.reused > 0 || f.leaked.is_some() || f.overdue)
        .count();
    let fine = total.saturating_sub(problems);
    let score = fine
        .saturating_mul(100)
        .checked_div(total)
        .map_or(100, |s| u8::try_from(s).unwrap_or(100));
    let advise = |site: &dyn Fn(&Login) -> Option<String>| {
        let mut found: Vec<SiteAdvice> = logins
            .iter()
            .filter_map(|l| {
                Some(SiteAdvice {
                    site: site(l)?,
                    vault: l.vault.clone(),
                    vault_name: l.vault_name.clone(),
                    item: l.item.clone(),
                    title: l.title.clone(),
                    subtitle: l.subtitle.clone(),
                })
            })
            .collect();
        found.sort_by_cached_key(|a| a.title.to_lowercase());
        found
    };
    let two_step = advise(&|l| l.site.clone().filter(|s| !l.has_code && offers_codes(s)));
    let insecure = advise(&|l| l.insecure.clone());
    Health {
        logins: total,
        findings,
        leaks_checked,
        score,
        two_step,
        insecure,
        cards: Vec::new(),
    }
}

/// Runs the check on the open vaults.
///
/// # Errors
///
/// Returns [`AppError::Locked`] when the vaults are locked.
pub fn run(state: &crate::state::AppState, check_leaks: bool) -> Result<Health, AppError> {
    let (logins, cards) = state.read_session(|s| Ok((collect(s), collect_cards(s))))?;
    let real: &dyn Fn(&str) -> Outcome = &crate::breach::check;
    let now = crate::state::now_ms();
    let health = analyse(&logins, check_leaks.then_some(real), now);
    Ok(Health {
        cards: cards_due(cards, now),
        ..health
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(title: &str, password: &str) -> Login {
        Login {
            vault: "v".into(),
            vault_name: "Personal".into(),
            item: title.into(),
            title: title.into(),
            subtitle: String::new(),
            password: Zeroizing::new(password.into()),
            site: None,
            has_code: false,
            expires: None,
            insecure: None,
        }
    }

    #[test]
    fn dates_are_written_as_calendar_days() {
        assert_eq!(date_of(0), "1970-01-01");
        assert_eq!(date_of(951_782_400_000), "2000-02-29");
        assert_eq!(date_of(1_798_761_599_999), "2026-12-31");
        assert_eq!(date_of(1_798_761_600_000), "2027-01-01");
    }

    #[test]
    fn logins_due_for_a_change_are_listed() {
        // 2027-01-01.
        let now = 1_798_761_600_000;
        let mut past = login("Past", "plunder-ostrich-velvet-9");
        past.expires = Some("2026-12-31".into());
        let mut today = login("Today", "harbor-quiet-lantern-4");
        today.expires = Some("2027-01-01".into());
        let mut soon = login("Soon", "copper-meadow-ripple-7");
        soon.expires = Some("2027-01-20".into());
        let mut later = login("Later", "tundra-violet-anchor-2");
        later.expires = Some("2027-06-01".into());
        let health = analyse(&[past, today, soon, later], None, now);
        let due: Vec<(&str, bool)> = health
            .findings
            .iter()
            .map(|f| (f.title.as_str(), f.overdue))
            .collect();
        assert_eq!(due, [("Past", true), ("Today", true), ("Soon", false)]);
        // Only the two whose date has come count against the score.
        assert_eq!(health.score, 50);
    }

    #[test]
    fn sites_that_offer_codes_are_suggested() {
        assert!(offers_codes("github.com"));
        assert!(offers_codes("Gist.GitHub.com"));
        assert!(!offers_codes("example.invalid"));
        assert!(!offers_codes("com"));
        let mut with = login("GitHub", "x8#Lq2!vR9@mT4zW");
        with.site = Some("github.com".into());
        let mut done = login("GitLab", "Qm7$wE2^rT9&yU4i");
        done.site = Some("gitlab.com".into());
        done.has_code = true;
        let health = analyse(&[with, done], None, 0);
        assert_eq!(health.two_step.len(), 1);
        assert_eq!(health.two_step[0].site, "github.com");
        assert_eq!(health.score, 100);
    }

    #[test]
    fn websites_without_https_are_listed_but_not_home_ones() {
        assert_eq!(
            insecure_host("http://shop.example.com/login").as_deref(),
            Some("shop.example.com")
        );
        assert_eq!(insecure_host("http://8.8.8.8").as_deref(), Some("8.8.8.8"));
        for fine in [
            "https://shop.example.com",
            "shop.example.com",
            "http://192.168.1.1",
            "http://localhost:3000",
            "http://printer",
            "http://nas.local/",
            "http://[::1]/",
            "androidapp://com.example",
            "",
        ] {
            assert_eq!(insecure_host(fine), None, "{fine}");
        }
        let mut shop = login("Shop", "x8#Lq2!vR9@mT4zW");
        shop.insecure = insecure_host("http://shop.example.com");
        let health = analyse(&[shop], None, 0);
        assert_eq!(health.insecure[0].site, "shop.example.com");
        assert_eq!(health.score, 100);
    }

    #[test]
    fn documents_go_by_the_day() {
        let paper = |date: &str| Card {
            vault: "v".into(),
            vault_name: "Personal".into(),
            item: date.into(),
            title: date.into(),
            month: date.chars().take(7).collect(),
            date: Some(date.into()),
        };
        // 2027-01-01, and 60 days on.
        let all = ["2027-03-03", "2027-03-02", "2027-01-01", "2026-12-31"];
        let due: Vec<(String, bool)> = cards_due(all.map(paper).into(), 1_798_761_600_000)
            .into_iter()
            .map(|c| (c.title, c.expired))
            .collect();
        assert_eq!(
            due,
            [
                ("2026-12-31".to_owned(), true),
                ("2027-01-01".to_owned(), false),
                ("2027-03-02".to_owned(), false),
            ]
        );
    }

    #[test]
    fn cards_about_to_expire_are_listed_soonest_first() {
        let card = |title: &str, month: &str| Card {
            vault: "v".into(),
            vault_name: "Personal".into(),
            item: title.into(),
            title: title.into(),
            month: month.into(),
            date: None,
        };
        // 2027-01-01; 60 days on is 2 March, so February's end is within it.
        let cards = vec![
            card("Later", "2027-03"),
            card("Next", "2027-02"),
            card("This", "2027-01"),
            card("Old", "2026-12"),
        ];
        let due: Vec<(String, bool)> = cards_due(cards, 1_798_761_600_000)
            .into_iter()
            .map(|c| (c.title, c.expired))
            .collect();
        assert_eq!(
            due,
            [
                ("Old".to_owned(), true),
                ("This".to_owned(), false),
                ("Next".to_owned(), false)
            ]
        );
    }

    #[test]
    fn finds_weak_and_reused_passwords() {
        let logins = [
            login("Mail", "correct-Horse-battery-staple-91"),
            login("Shop", "correct-Horse-battery-staple-91"),
            login("Bank", "password1"),
            login("News", "x8#Lq2!vR9@mT4zW"),
        ];
        let health = analyse(&logins, None, 0);
        assert_eq!(health.logins, 4);
        assert!(!health.leaks_checked);
        let titles: Vec<_> = health.findings.iter().map(|f| f.title.as_str()).collect();
        assert_eq!(titles, ["Mail", "Shop", "Bank"]);
        assert_eq!(health.findings[0].reused, 1);
        assert!(health.findings[2].weak);
        assert_eq!(health.score, 25);
    }

    #[test]
    fn leaked_passwords_come_first_and_are_checked_once() {
        let logins = [
            login("A", "x8#Lq2!vR9@mT4zW"),
            login("B", "Tr0ub4dor&3-horse-staple"),
            login("C", "Tr0ub4dor&3-horse-staple"),
        ];
        let asked = std::cell::Cell::new(0);
        let check = |p: &str| {
            asked.set(asked.get() + 1);
            if p.starts_with("Tr0ub") {
                Outcome::Breached(42)
            } else {
                Outcome::NotFound
            }
        };
        let health = analyse(&logins, Some(&check), 0);
        assert_eq!(asked.get(), 2);
        assert!(health.leaks_checked);
        assert_eq!(health.findings.len(), 2);
        assert!(health.findings.iter().all(|f| f.leaked == Some(42)));
    }

    #[test]
    fn an_unreachable_service_is_not_reported_as_safe() {
        let logins = [login("A", "x8#Lq2!vR9@mT4zW")];
        let check = |_: &str| Outcome::Unknown;
        let health = analyse(&logins, Some(&check), 0);
        assert!(!health.leaks_checked);
        assert!(health.findings.is_empty());
    }

    #[test]
    fn no_logins_scores_full_marks() {
        let health = analyse(&[], None, 0);
        assert_eq!(health.score, 100);
        assert!(health.findings.is_empty());
    }
}
