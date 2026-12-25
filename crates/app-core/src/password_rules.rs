//! What a site accepts as a password: from Apple's list of known sites
//! (`data/PASSWORD-RULES-NOTICE.md`) or the page's own `passwordrules`
//! attribute, in the same format
//! (<https://developer.apple.com/password-rules/>), so a generated password
//! isn't turned down.

use std::collections::BTreeSet;

/// One site a line: the host, a tab, its rules.
const SITES: &str = include_str!("../data/password-rules.txt");

/// The longest rules read, from a page.
const MAX_RULES: usize = 2000;

/// How long a password is made when the site doesn't mind.
const USUAL_LENGTH: usize = 20;
const LONGEST: usize = 64;

// As the generator's: without the ones that look alike.
const LOWER: &str = "abcdefghijkmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
const DIGITS: &str = "23456789";
const SPECIAL: &str = "!#$%&*+-=?@^_~";

/// What a password must be like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rules {
    /// Its length.
    pub length: usize,
    /// At least one character of each of these.
    pub required: Vec<Vec<char>>,
    /// The characters it is made of.
    pub from: Vec<char>,
    /// At most this many of the same character in a row.
    pub in_a_row: Option<usize>,
}

/// What a page says about its field for a new password.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Field {
    /// Its `passwordrules`.
    pub rules: Option<String>,
    /// Its `minlength`.
    pub min: Option<usize>,
    /// Its `maxlength`.
    pub max: Option<usize>,
}

/// The rules for the site at `url`: those known for it, or else what its
/// page says. `None` when there are none to follow.
#[must_use]
pub fn for_site(url: &str, field: &Field) -> Option<Rules> {
    let text = known(url).or_else(|| field.rules.as_deref().filter(|r| r.len() <= MAX_RULES));
    // A field that takes what is made anyway sets no rule.
    let tight =
        field.min.is_some_and(|n| n > USUAL_LENGTH) || field.max.is_some_and(|n| n < 40 && n > 0);
    if text.is_none() && !tight {
        return None;
    }
    read(text.unwrap_or_default(), field.min, field.max)
}

/// The rules Apple's list has for the site, or for one it's under.
fn known(url: &str) -> Option<&'static str> {
    let host = crate::items::host(url)?;
    let mut under = host.as_str();
    loop {
        let found = SITES.lines().find_map(|line| {
            let (site, rules) = line.split_once('\t')?;
            (site == under).then_some(rules)
        });
        if found.is_some() {
            return found;
        }
        under = under.split_once('.')?.1;
    }
}

/// Reads rules. `None` for ones no password could meet.
fn read(text: &str, field_min: Option<usize>, field_max: Option<usize>) -> Option<Rules> {
    let mut required: Vec<Vec<char>> = Vec::new();
    let mut allowed: BTreeSet<char> = BTreeSet::new();
    let (mut min, mut max) = (field_min.unwrap_or(0), field_max.filter(|n| *n > 0));
    let mut in_a_row = None;
    for rule in parts(text, ';') {
        let Some((name, value)) = rule.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "minlength" => min = min.max(value.parse().unwrap_or(0)),
            "maxlength" => {
                if let Ok(n) = value.parse::<usize>() {
                    max = Some(max.map_or(n, |m| m.min(n)));
                }
            }
            "max-consecutive" => in_a_row = value.parse().ok().filter(|n| *n > 0),
            "required" => {
                let set: BTreeSet<char> = parts(value, ',').iter().flat_map(|c| class(c)).collect();
                if !set.is_empty() {
                    required.push(set.into_iter().collect());
                }
            }
            "allowed" => allowed.extend(parts(value, ',').iter().flat_map(|c| class(c))),
            _ => {}
        }
    }
    if required.is_empty() {
        if allowed.is_empty() {
            // Nothing said about characters: ones hardly any site refuses.
            required = [LOWER, UPPER, DIGITS, "-"]
                .map(|s| s.chars().collect())
                .into();
        } else {
            // The kinds it takes, each at least once.
            required = [LOWER, UPPER, DIGITS]
                .map(|s| s.chars().filter(|c| allowed.contains(c)).collect())
                .into_iter()
                .filter(|s: &Vec<char>| !s.is_empty())
                .collect();
        }
    }
    let from: BTreeSet<char> = required.iter().flatten().copied().chain(allowed).collect();
    let length = USUAL_LENGTH
        .max(min)
        .min(max.unwrap_or(LONGEST))
        .min(LONGEST);
    if length < min || length < required.len() || length == 0 || from.len() < 2 {
        return None;
    }
    Some(Rules {
        length,
        required,
        from: from.into_iter().collect(),
        in_a_row,
    })
}

/// Splits at `mark`, but not inside a `[…]` of characters.
fn parts(text: &str, mark: char) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut inside = false;
    let mut first = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        // `]` closes, except as a set's first character or doubled at its
        // end, where it is one of the characters.
        if inside && c == ']' && !first && chars.peek() != Some(&']') {
            inside = false;
        } else if !inside && c == '[' {
            inside = true;
            first = true;
            if let Some(last) = out.last_mut() {
                last.push(c);
            }
            continue;
        } else if !inside && c == mark {
            out.push(String::new());
            continue;
        }
        first = false;
        if let Some(last) = out.last_mut() {
            last.push(c);
        }
    }
    out.retain(|p| !p.trim().is_empty());
    out
}

/// The characters of a class: a name, or `[…]`.
fn class(text: &str) -> Vec<char> {
    let text = text.trim();
    if let Some(set) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        return set.chars().filter(char::is_ascii_graphic).collect();
    }
    match text.to_ascii_lowercase().as_str() {
        "lower" => LOWER.chars().collect(),
        "upper" => UPPER.chars().collect(),
        "digit" => DIGITS.chars().collect(),
        "special" => SPECIAL.chars().collect(),
        "ascii-printable" | "unicode" => [LOWER, UPPER, DIGITS, SPECIAL].concat().chars().collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(rules: &Rules, c: char) -> bool {
        rules.from.contains(&c)
    }

    #[test]
    fn known_sites_and_the_ones_under_them() {
        let none = Field::default();
        let rules = for_site("https://www.accor.com/login", &none).expect("known");
        assert_eq!((rules.length, rules.required.len()), (20, 4));
        let rules = for_site("shop.163.com", &none).expect("known");
        assert_eq!(rules.length, 16);
        assert_eq!(for_site("https://example.com", &none), None);
        assert_eq!(for_site("", &none), None);
        assert_eq!(for_site("https://notaccor.com", &none), None);
    }

    #[test]
    fn every_known_rule_can_be_met() {
        for line in SITES.lines() {
            let (site, text) = line.split_once('\t').expect("a tab");
            let rules = read(text, None, None).unwrap_or_else(|| panic!("{site}: {text}"));
            for _ in 0..3 {
                let made = crate::generator::by_rules(&rules).expect(site);
                let made = made.password.as_str();
                assert_eq!(made.chars().count(), rules.length, "{site}");
                assert!(made.chars().all(|c| rules.from.contains(&c)), "{site}");
                for set in &rules.required {
                    assert!(made.chars().any(|c| set.contains(&c)), "{site}: {made}");
                }
            }
        }
    }

    #[test]
    fn marks_inside_a_set_are_characters() {
        let rules = read(
            "minlength: 8; required: lower; required: [-;,:]; allowed: digit, []!];",
            None,
            None,
        )
        .expect("rules");
        for c in ['-', ';', ',', ':', ']', '!', '2'] {
            assert!(has(&rules, c), "{c}");
        }
        assert!(!has(&rules, 'A') && !has(&rules, '['));
        let ends = read("required: [!@]]; required: digit;", None, None).expect("rules");
        assert!(has(&ends, ']') && has(&ends, '3'));
    }

    #[test]
    fn a_page_can_say_so_itself() {
        let page = |rules: Option<&str>, min, max| {
            let field = Field {
                rules: rules.map(str::to_owned),
                min,
                max,
            };
            for_site("https://example.com/join", &field)
        };
        let rules = page(
            Some("maxlength: 12; required: digit; allowed: lower"),
            None,
            None,
        );
        assert_eq!(rules.map(|r| r.length), Some(12));
        // The field takes less than the rules say.
        let rules = page(Some("maxlength: 30; required: lower"), None, Some(10));
        assert_eq!(rules.map(|r| r.length), Some(10));
        let rules = page(None, None, Some(16)).expect("short");
        assert_eq!(
            (rules.length, has(&rules, '-'), has(&rules, '!')),
            (16, true, false)
        );
        // Nothing that matters.
        assert_eq!(page(None, Some(8), Some(128)), None);
        // Rules nothing can meet are left alone.
        assert_eq!(
            page(
                Some("maxlength: 2; required: lower; required: upper; required: digit"),
                None,
                None
            ),
            None
        );
        assert_eq!(page(Some("minlength: 90"), None, None), None);
        assert_eq!(page(Some("allowed: [a]"), None, None), None);
        assert_eq!(page(Some(&"x".repeat(5000)), None, None), None);
    }
}
