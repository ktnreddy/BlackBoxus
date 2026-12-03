//! The brand logo shown next to an item, chosen from its saved website.
//!
//! The logos ship inside the app (data/site-logos.deflate, from Simple
//! Icons; see data/build-site-logos.py), and the match is made here, on
//! the device. Nothing is fetched, so no one learns which sites someone
//! has accounts on.
//!
//! A site gets a logo only when its registrable domain (from the Public
//! Suffix List) is a brand's own: "accounts.google.com" and "google.co.uk"
//! show Google's. Pages on shared hosting such as "someone.github.io" get
//! none, so a personal page never borrows a company's brand.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use serde::Serialize;

static DATA: &[u8] = include_bytes!("../data/site-logos.deflate");

/// Sites whose name isn't the logo's: domain → logo.
const OTHER_NAMES: &[(&str, &str)] = &[
    ("twitter.com", "x"),
    ("t.co", "x"),
    ("youtu.be", "youtube"),
    ("fb.com", "facebook"),
    ("messenger.com", "messenger"),
    ("wa.me", "whatsapp"),
    ("steampowered.com", "steam"),
    ("steamcommunity.com", "steam"),
    ("proton.me", "proton"),
    ("protonmail.com", "protonmail"),
    ("pm.me", "protonmail"),
    ("me.com", "icloud"),
    ("mac.com", "icloud"),
    ("appleid.apple.com", "apple"),
    ("googlemail.com", "gmail"),
    ("mail.google.com", "gmail"),
    ("drive.google.com", "googledrive"),
    ("play.google.com", "googleplay"),
    ("maps.google.com", "googlemaps"),
    ("cloud.google.com", "googlecloud"),
    ("music.youtube.com", "youtubemusic"),
    ("ig.me", "instagram"),
    ("x.ai", "x"),
    ("battle.net", "battledotnet"),
    ("ea.com", "ea"),
    ("epicgames.com", "epicgames"),
    ("bankofamerica.com", "bankofamerica"),
    ("wellsfargo.com", "wellsfargo"),
    ("revolut.com", "revolut"),
];

/// A logo: one outline on a 24x24 grid, filled, and the colours to draw
/// it in, chosen so it reads on the app's dark tiles.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SiteLogo {
    /// The outline, with only M, L, C and Z in absolute coordinates.
    pub path: &'static str,
    /// The tile's colour, `#RRGGBB`: the brand's, or `None` for the app's
    /// own dark tile when the brand's colour is too dark to see.
    pub tile: Option<String>,
    /// The logo's colour on that tile, `#FFFFFF` or `#000000`.
    pub ink: &'static str,
}

/// Every logo, by name: (brand colour, outline). Unpacked on first use.
fn table() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static TABLE: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut text = String::new();
        if flate2::read::DeflateDecoder::new(DATA)
            .read_to_string(&mut text)
            .is_err()
        {
            return HashMap::new();
        }
        // Kept for the life of the app, like the data it came from.
        let text: &'static str = Box::leak(text.into_boxed_str());
        text.lines()
            .filter_map(|line| {
                let mut parts = line.split('\t');
                Some((parts.next()?, (parts.next()?, parts.next()?)))
            })
            .collect()
    })
}

/// The logo for a site's host name, such as "github.com", if one fits.
#[must_use]
pub fn for_host(host: &str) -> Option<&'static str> {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let table = table();
    let named = |name: &str| table.get_key_value(name).map(|(k, _)| *k);
    if let Some((_, logo)) = OTHER_NAMES.iter().find(|(site, _)| *site == host) {
        return named(logo);
    }
    let domain = psl::domain(host.as_bytes())?;
    // Only a public suffix run by a registry, not shared hosting.
    if domain.suffix().typ() != Some(psl::Type::Icann) {
        return None;
    }
    let domain = std::str::from_utf8(domain.as_bytes()).ok()?;
    if let Some((_, logo)) = OTHER_NAMES.iter().find(|(site, _)| *site == domain) {
        return named(logo);
    }
    let name = domain.split('.').next()?;
    if name.len() < 2 {
        return None;
    }
    named(name).or_else(|| named(&name.replace('-', "")))
}

/// The drawing for each named logo; unknown names are left out.
#[must_use]
pub fn logos(names: &[String]) -> HashMap<String, SiteLogo> {
    let table = table();
    names
        .iter()
        .filter_map(|name| {
            let (hex, path) = table.get(name.as_str())?;
            let (tile, ink) = colours(hex);
            Some((name.clone(), SiteLogo { path, tile, ink }))
        })
        .collect()
}

/// Brand colour → (tile, ink). Near-black brands sit on the app's own
/// dark tile in white; very light ones get black ink.
fn colours(hex: &str) -> (Option<String>, &'static str) {
    let channel = |range: std::ops::Range<usize>| {
        let c =
            f64::from(u8::from_str_radix(hex.get(range).unwrap_or("00"), 16).unwrap_or(0)) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * channel(0..2) + 0.7152 * channel(2..4) + 0.0722 * channel(4..6);
    if luminance < 0.03 {
        (None, "#FFFFFF")
    } else if luminance > 0.45 {
        (Some(format!("#{hex}")), "#000000")
    } else {
        (Some(format!("#{hex}")), "#FFFFFF")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_a_brands_own_sites() {
        assert_eq!(for_host("github.com"), Some("github"));
        assert_eq!(for_host("www.github.com"), Some("github"));
        assert_eq!(for_host("accounts.google.com"), Some("google"));
        assert_eq!(for_host("google.co.uk"), Some("google"));
        assert_eq!(for_host("mail.google.com"), Some("gmail"));
        assert_eq!(for_host("twitter.com"), Some("x"));
        assert_eq!(for_host("Netflix.COM."), Some("netflix"));
    }

    #[test]
    fn leaves_other_sites_alone() {
        // Shared hosting: someone's own page, not GitHub's or Vercel's.
        assert_eq!(for_host("someone.github.io"), None);
        assert_eq!(for_host("someone.vercel.app"), None);
        // Look-alikes and unknown sites.
        assert_eq!(for_host("github.com.example.net"), None);
        assert_eq!(for_host("githubb.com"), None);
        assert_eq!(for_host("bank-of-example.test"), None);
        assert_eq!(for_host("localhost"), None);
        assert_eq!(for_host(""), None);
    }

    #[test]
    fn every_other_name_has_a_logo() {
        for (site, logo) in OTHER_NAMES {
            assert!(
                table().contains_key(logo),
                "{site} → {logo} isn't in the set"
            );
        }
    }

    #[test]
    fn draws_logos_readably() {
        let got = logos(&[
            "github".into(),
            "netflix".into(),
            "snapchat".into(),
            "nope".into(),
        ]);
        assert_eq!(got.len(), 3);
        // GitHub is near-black: the app's tile, white logo.
        assert_eq!(got["github"].tile, None);
        assert_eq!(got["github"].ink, "#FFFFFF");
        assert_eq!(got["netflix"].tile.as_deref(), Some("#E50914"));
        assert_eq!(got["netflix"].ink, "#FFFFFF");
        // Snapchat's yellow takes black.
        assert_eq!(got["snapchat"].ink, "#000000");
        assert!(got["github"].path.starts_with('M'));
        assert!(
            got["github"]
                .path
                .chars()
                .all(|c| "MLCZ0123456789.- ".contains(c))
        );
    }
}
