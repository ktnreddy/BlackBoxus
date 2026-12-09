//! The logo shown next to an item, chosen from its saved website.
//!
//! The logos ship inside the app (data/site-logos.deflate: full-colour
//! logos from gilbarbara/logos, and Simple Icons in each brand's colour
//! for the rest; see data/build-site-logos.py). The match is made here, on
//! the device, and the logo is drawn here too, so every app shows the same
//! picture. Nothing is fetched, so no one learns which sites someone has
//! accounts on.
//!
//! A site gets a logo only when its registrable domain (from the Public
//! Suffix List) is a brand's own: "accounts.google.com" and "google.co.uk"
//! show Google's. Pages on shared hosting such as "someone.github.io" get
//! none, so a personal page never borrows a company's brand.

use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

use base64::Engine as _;
use resvg::{tiny_skia, usvg};
use serde::Serialize;

static DATA: &[u8] = include_bytes!("../data/site-logos.deflate");

/// Sites whose logo isn't named after their domain: host or domain → logo.
const OTHER_NAMES: &[(&str, &str)] = &[
    ("gmail.com", "google-gmail"),
    ("googlemail.com", "google-gmail"),
    ("mail.google.com", "google-gmail"),
    ("drive.google.com", "google-drive"),
    ("docs.google.com", "google-drive"),
    ("photos.google.com", "google-photos"),
    ("meet.google.com", "google-meet"),
    ("calendar.google.com", "google-calendar"),
    ("keep.google.com", "google-keep"),
    ("play.google.com", "google-play"),
    ("pay.google.com", "google-pay"),
    ("wallet.google.com", "google-wallet"),
    ("gemini.google.com", "google-gemini"),
    ("analytics.google.com", "google-analytics"),
    ("ads.google.com", "google-ads"),
    ("cloud.google.com", "google-cloud"),
    ("console.cloud.google.com", "google-cloud"),
    ("maps.google.com", "googlemaps"),
    ("music.youtube.com", "youtubemusic"),
    ("youtu.be", "youtube"),
    ("twitter.com", "x"),
    ("t.co", "x"),
    ("fb.com", "facebook"),
    ("ig.me", "instagram"),
    ("wa.me", "whatsapp"),
    ("live.com", "microsoft"),
    ("outlook.com", "microsoft"),
    ("hotmail.com", "microsoft"),
    ("office.com", "microsoft"),
    ("microsoftonline.com", "microsoft"),
    ("teams.microsoft.com", "microsoft-teams"),
    ("azure.com", "microsoft-azure"),
    ("me.com", "icloud"),
    ("mac.com", "icloud"),
    ("steampowered.com", "steam"),
    ("steamcommunity.com", "steam"),
    ("proton.me", "proton"),
    ("mail.proton.me", "protonmail"),
    ("drive.proton.me", "protondrive"),
    ("protonmail.com", "protonmail"),
    ("pm.me", "protonmail"),
    ("battle.net", "battledotnet"),
];

/// A logo drawn for the screens: a square PNG, transparent around the
/// logo, and the tile to put it on.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct LogoImage {
    /// The picture, PNG, base64 (standard alphabet).
    pub png: String,
    /// "light" for a white tile, "dark" for a logo too pale for white, or
    /// "full" for a logo that is itself a filled square (Netflix's, say):
    /// it fills the whole tile, as an app icon would, rather than sitting
    /// as a small square inside a white one.
    pub tile: &'static str,
    /// For a "full" logo, the colour along its edge ("#e50914"), to fill
    /// the tile behind it: the tile's corners and the logo's soft edge
    /// then show that colour, not a white rim. `None` for other logos.
    pub fill: Option<String>,
}

/// Every logo, by name: (tile, SVG). Unpacked on first use.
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
                let mut parts = line.splitn(3, '\t');
                let name = parts.next()?;
                let tile = if parts.next()? == "dark" {
                    "dark"
                } else {
                    "light"
                };
                Some((name, (tile, parts.next()?)))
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
    let other = |site: &str| {
        OTHER_NAMES
            .iter()
            .find(|(s, _)| *s == site)
            .and_then(|(_, logo)| named(logo))
    };
    let domain = psl::domain(host.as_bytes())?;
    // Only a public suffix run by a registry, not shared hosting.
    if domain.suffix().typ() != Some(psl::Type::Icann) {
        return None;
    }
    let domain = std::str::from_utf8(domain.as_bytes()).ok()?;
    if let Some(logo) = other(host).or_else(|| other(domain)) {
        return Some(logo);
    }
    let name = domain.split('.').next()?;
    if name.len() < 2 {
        return None;
    }
    named(name).or_else(|| named(&name.replace('-', "")))
}

/// The named logos drawn `size` pixels square; unknown names are left out.
#[must_use]
pub fn logos(names: &[String], size: u32) -> HashMap<String, LogoImage> {
    let size = size.clamp(16, 512);
    let table = table();
    names
        .iter()
        .filter_map(|name| {
            let (tile, svg) = table.get(name.as_str())?;
            let mut pixmap = draw(svg, size)?;
            let square = square_fill(&pixmap);
            if let Some((colour, bounds)) = square {
                pixmap = full_tile(svg, size, bounds, colour)?;
            }
            let fill = square.map(|(colour, _)| colour);
            let tile = if fill.is_some() { "full" } else { tile };
            Some((
                name.clone(),
                LogoImage {
                    png: base64::engine::general_purpose::STANDARD
                        .encode(pixmap.encode_png().ok()?),
                    tile,
                    fill: fill.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}")),
                },
            ))
        })
        .collect()
}

/// If a drawn logo is a filled square, like an app icon, the colour
/// most of its edge has: what it covers is about as tall as it is wide,
/// fills most of the picture, and is solid all along a square just inside
/// its edge. A circle isn't solid in that square's corners, so round logos
/// stay on their tile; holes in the middle (LinkedIn's letters) don't
/// matter.
/// Also gives where the square is: left, top, right, bottom.
fn square_fill(pixmap: &tiny_skia::Pixmap) -> Option<([u8; 3], [u32; 4])> {
    let solid = |x: u32, y: u32| pixmap.pixel(x, y).is_some_and(|p| p.alpha() > 200);
    let (width, height) = (pixmap.width(), pixmap.height());
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0u32, 0u32);
    let mut any = false;
    for y in 0..height {
        for x in 0..width {
            if solid(x, y) {
                any = true;
                left = left.min(x);
                top = top.min(y);
                right = right.max(x);
                bottom = bottom.max(y);
            }
        }
    }
    if !any {
        return None;
    }
    let (w, h) = (right.saturating_sub(left), bottom.saturating_sub(top));
    let side = width.min(height);
    let square =
        w.saturating_mul(10) >= h.saturating_mul(9) && h.saturating_mul(10) >= w.saturating_mul(9);
    let big = w.min(h).saturating_mul(5) >= side.saturating_mul(4);
    if !square || !big {
        return None;
    }
    // A square ring an eighth of the way in from the outline.
    let (dx, dy) = (w / 8, h / 8);
    let (x0, y0, x1, y1) = (
        left.saturating_add(dx),
        top.saturating_add(dy),
        right.saturating_sub(dx),
        bottom.saturating_sub(dy),
    );
    let mut ring = 0u32;
    let mut filled = 0u32;
    let mut colours: HashMap<[u8; 3], u32> = HashMap::new();
    let mut look = |x: u32, y: u32| {
        ring = ring.saturating_add(1);
        if let Some(p) = pixmap.pixel(x, y).filter(|p| p.alpha() > 200) {
            filled = filled.saturating_add(1);
            let c = p.demultiply();
            let n = colours.entry([c.red(), c.green(), c.blue()]).or_default();
            *n = n.saturating_add(1);
        }
    };
    for x in x0..=x1 {
        look(x, y0);
        look(x, y1);
    }
    for y in y0..=y1 {
        look(x0, y);
        look(x1, y);
    }
    if filled.saturating_mul(100) < ring.saturating_mul(95) {
        return None;
    }
    colours
        .into_iter()
        .max_by_key(|(c, n)| (*n, *c))
        .map(|(c, _)| (c, [left, top, right, bottom]))
}

/// A square logo drawn again to fill the whole picture, with nothing left
/// see-through: outside its shape (its rounded corners, its soft edge)
/// becomes `fill`, its own colour, and holes inside it (LinkedIn's
/// letters) become white, as the logo is meant to be seen. Clipped to
/// any tile, it then shows no white rim.
fn full_tile(svg: &str, size: u32, bounds: [u32; 4], fill: [u8; 3]) -> Option<tiny_skia::Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let side = f32::from(u16::try_from(size).ok()?);
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = (side / w).min(side / h);
    let px = |v: u32| u16::try_from(v).ok().map(f32::from);
    let [left, top, right, bottom] = bounds;
    let (left, top) = (px(left)?, px(top)?);
    let (right, bottom) = (px(right)? + 1.0, px(bottom)? + 1.0);
    // Where the first drawing put the square, stretched to the edges.
    let grow = side / (right - left).max(bottom - top).max(1.0);
    let transform = tiny_skia::Transform::from_scale(scale, scale)
        .post_translate((side - w * scale) / 2.0, (side - h * scale) / 2.0)
        .post_translate(-left, -top)
        .post_scale(grow, grow);
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let outside = outside(&pixmap);
    for (pixel, out) in pixmap.pixels_mut().iter_mut().zip(outside) {
        let under = if out { fill } else { [255, 255, 255] };
        let see_through = 255u16.saturating_sub(u16::from(pixel.alpha()));
        // Premultiplied: the colour already carries its own alpha.
        let over = |c: u8, u: u8| {
            let mixed = u16::from(c).saturating_add(u16::from(u).saturating_mul(see_through) / 255);
            u8::try_from(mixed.min(255)).unwrap_or(255)
        };
        let [r, g, b] = under;
        if let Some(c) = tiny_skia::PremultipliedColorU8::from_rgba(
            over(pixel.red(), r),
            over(pixel.green(), g),
            over(pixel.blue(), b),
            255,
        ) {
            *pixel = c;
        }
    }
    Some(pixmap)
}

/// Which pixels are outside a logo's shape: see-through ones reached
/// from the picture's edge without crossing the logo.
fn outside(pixmap: &tiny_skia::Pixmap) -> Vec<bool> {
    let (width, height) = (pixmap.width(), pixmap.height());
    let open = |x: u32, y: u32| pixmap.pixel(x, y).is_some_and(|p| p.alpha() < 250);
    let index = |x: u32, y: u32| usize::try_from(y.saturating_mul(width).saturating_add(x)).ok();
    let mut seen = vec![false; pixmap.pixels().len()];
    let mut todo: Vec<(u32, u32)> = Vec::new();
    for x in 0..width {
        todo.push((x, 0));
        todo.push((x, height.saturating_sub(1)));
    }
    for y in 0..height {
        todo.push((0, y));
        todo.push((width.saturating_sub(1), y));
    }
    while let Some((x, y)) = todo.pop() {
        if !open(x, y) {
            continue;
        }
        let Some(slot) = index(x, y).and_then(|i| seen.get_mut(i)) else {
            continue;
        };
        if *slot {
            continue;
        }
        *slot = true;
        if let Some(l) = x.checked_sub(1) {
            todo.push((l, y));
        }
        if let Some(u) = y.checked_sub(1) {
            todo.push((x, u));
        }
        if x.saturating_add(1) < width {
            todo.push((x.saturating_add(1), y));
        }
        if y.saturating_add(1) < height {
            todo.push((x, y.saturating_add(1)));
        }
    }
    seen
}

/// Draws an SVG centred in a `size`-pixel square, keeping its shape.
fn draw(svg: &str, size: u32) -> Option<tiny_skia::Pixmap> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(size, size)?;
    let side = f32::from(u16::try_from(size).ok()?);
    let (w, h) = (tree.size().width(), tree.size().height());
    let scale = (side / w).min(side / h);
    let transform = tiny_skia::Transform::from_scale(scale, scale)
        .post_translate((side - w * scale) / 2.0, (side - h * scale) / 2.0);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(pixmap)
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
        assert_eq!(for_host("mail.google.com"), Some("google-gmail"));
        assert_eq!(for_host("gmail.com"), Some("google-gmail"));
        assert_eq!(for_host("login.live.com"), Some("microsoft"));
        assert_eq!(for_host("twitter.com"), Some("x"));
        assert_eq!(for_host("Netflix.COM."), Some("netflix"));
        // A brand only in the one-colour set.
        assert_eq!(for_host("chase.com"), Some("chase"));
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
    fn square_logos_fill_their_tile() {
        let names: Vec<String> = ["netflix", "linkedin", "spotify", "github", "youtube"]
            .map(String::from)
            .to_vec();
        let got = logos(&names, 64);
        assert_eq!(got["netflix"].tile, "full");
        assert_eq!(got["linkedin"].tile, "full");
        // The tile behind takes the logo's own colour, so no white shows,
        // and the picture itself has nothing see-through left.
        assert_eq!(got["linkedin"].fill.as_deref(), Some("#0a66c2"));
        assert!(got["netflix"].fill.is_some());
        assert_eq!(got["github"].fill, None);
        for name in ["netflix", "linkedin"] {
            let png = base64::engine::general_purpose::STANDARD
                .decode(&got[name].png)
                .unwrap_or_default();
            let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("a picture");
            assert!(pixmap.pixels().iter().all(|p| p.alpha() == 255), "{name}");
        }
        // LinkedIn's letters stay white, not blue.
        let png = base64::engine::general_purpose::STANDARD
            .decode(&got["linkedin"].png)
            .unwrap_or_default();
        let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("a picture");
        assert!(
            pixmap
                .pixels()
                .iter()
                .any(|p| p.red() > 240 && p.green() > 240 && p.blue() > 240)
        );
        // Round and wide ones stay on their white tile.
        assert_eq!(got["spotify"].tile, "light");
        assert_eq!(got["github"].tile, "light");
        assert_eq!(got["youtube"].tile, "light");
    }

    #[test]
    fn draws_logos() {
        let got = logos(&["google".into(), "chase".into(), "nope".into()], 96);
        assert_eq!(got.len(), 2);
        assert_eq!(got["google"].tile, "light");
        let png = base64::engine::general_purpose::STANDARD
            .decode(&got["google"].png)
            .unwrap_or_default();
        assert!(png.starts_with(b"\x89PNG"));
        // Something was drawn: not every pixel is see-through.
        let pixmap = tiny_skia::Pixmap::decode_png(&png).expect("a picture");
        assert_eq!((pixmap.width(), pixmap.height()), (96, 96));
        assert!(pixmap.pixels().iter().any(|p| p.alpha() > 0));
    }

    #[test]
    fn every_logo_draws() {
        let names: Vec<String> = table().keys().map(|k| (*k).to_owned()).collect();
        let drawn = logos(&names, 24);
        let missing: Vec<&String> = names.iter().filter(|n| !drawn.contains_key(*n)).collect();
        assert!(missing.is_empty(), "these didn't draw: {missing:?}");
    }
}
