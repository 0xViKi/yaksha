//! Addresses that are nearly the one that a login was saved for: of the same owner, or made to look
//! like it.

use unicode_security::skeleton;

use crate::Site;

/// Names shorter than this are often only one letter apart by chance.
const SHORTEST: usize = 5;

/// Whether both are parts of one website, such as `example.com` and `accounts.example.com`.
///
/// The public suffix list tells apart `a.github.io` and `b.github.io`, which have other owners.
pub fn related(saved: &Site, page: &Site) -> bool {
    let same = |a: &str, b: &str| owned(a).is_some_and(|name| owned(b) == Some(name));
    // An unencrypted page must never ask for the login of an encrypted one.
    saved != page && page.is_encrypted() && saved.is_encrypted() && same(saved.host(), page.host())
}

/// Whether the page's address could be taken for the saved one.
pub fn lookalike(saved: &Site, page: &Site) -> bool {
    let (Some(real), Some(other)) = (owned(saved.host()), owned(page.host())) else {
        return false;
    };
    if real == other {
        return false;
    }
    let (real, other) = (label(real), label(other));
    if real == other {
        // Companies have the same name in many countries.
        return false;
    }
    let seen = |name: &str| skeleton(name).collect::<String>().to_lowercase();
    let near = real.chars().count() >= SHORTEST && one_apart(&real, &other);
    seen(&real) == seen(&other) || near
}

/// The part that somebody registered, such as `example.co.uk`. Nothing for numbers, for names on
/// the local network, and for endings that are not on the list.
fn owned(host: &str) -> Option<&str> {
    let domain = psl::domain(host.as_bytes())?;
    domain.suffix().is_known().then(|| std::str::from_utf8(domain.as_bytes()).ok())?
}

/// Its first part, as people see it.
fn label(name: &str) -> String {
    let first = name.split('.').next().unwrap_or_default();
    idna::domain_to_unicode(first).0
}

/// One letter is added, missing, different, or two beside each other are swapped.
fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    let Some(at) = (0..long.len()).find(|i| short.get(*i) != long.get(*i)) else { return false };
    match long.len() - short.len() {
        0 => {
            let swapped = at + 1 < long.len()
                && short[at] == long[at + 1]
                && short[at + 1] == long[at]
                && short[at + 2..] == long[at + 2..];
            short[at + 1..] == long[at + 1..] || swapped
        }
        1 => short[at..] == long[at + 1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn sites(saved: &str, page: &str) -> (Site, Site) {
        (Site::saved(saved).unwrap(), Site::page(page).unwrap())
    }

    #[test]
    fn parts_of_one_website() {
        for (saved, page, expected) in [
            ("example.com", "https://accounts.example.com", true),
            ("accounts.example.com", "https://example.com", true),
            ("a.example.co.uk", "https://b.example.co.uk", true),
            ("example.com", "https://example.com:8443", true),
            ("example.com", "https://example.com", false),
            ("example.com", "http://accounts.example.com", false),
            ("http://example.com", "https://accounts.example.com", false),
            ("example.com", "https://example.com.evil.test", false),
            ("example.com", "https://notexample.com", false),
            ("a.co.uk", "https://b.co.uk", false),
            // Different customers of one host
            ("robin.github.io", "https://mara.github.io", false),
            ("one.pages.dev", "https://two.pages.dev", false),
            ("shop.myshopify.com", "https://other.myshopify.com", false),
            ("github.io", "https://robin.github.io", false),
            // Nobody knows who owns these
            ("192.0.2.1", "https://192.0.2.1:8443", false),
            ("10.0.0.1", "https://20.0.0.1", false),
            ("nas.local", "https://tv.local", false),
            ("localhost", "https://localhost:3000", false),
            ("a.test", "https://b.a.test", false),
        ] {
            let (saved, page) = sites(saved, page);
            assert_eq!(related(&saved, &page), expected, "{saved:?} and {page:?}");
        }
    }

    #[test]
    fn addresses_that_look_alike() {
        for (saved, page) in [
            ("example.com", "https://ex\u{430}mple.com"),
            ("paypal.com", "https://paypa1.com"),
            ("paypal.com", "https://login.paypall.com"),
            ("accounts.google.com", "https://accounts.g00gle.com"),
            ("modern.com", "https://rnodern.com"),
            ("github.com", "https://gihtub.com"),
            ("github.com", "https://githb.com"),
            ("github.com", "https://githubb.net"),
            ("b\u{fc}cher.de", "https://bucher.de"),
            ("ibm.com", "https://\u{456}bm.com"),
        ] {
            let (saved, page) = sites(saved, page);
            assert!(lookalike(&saved, &page), "{saved:?} and {page:?}");
            assert!(!related(&saved, &page));
        }
    }

    #[test]
    fn addresses_that_are_only_different() {
        for (saved, page) in [
            ("example.com", "https://example.com"),
            ("example.com", "https://accounts.example.com"),
            ("example.com", "https://example.de"),
            ("github.com", "https://gitlab.com"),
            ("ibm.com", "https://ibs.com"),
            ("192.0.2.1", "https://192.0.2.2"),
            ("localhost", "https://localhest"),
        ] {
            let (saved, page) = sites(saved, page);
            assert!(!lookalike(&saved, &page), "{saved:?} and {page:?}");
        }
    }

    proptest! {
        #[test]
        fn nothing_makes_it_panic(a in any::<String>(), b in any::<String>()) {
            if let (Some(a), Some(b)) = (Site::saved(&a), Site::saved(&b)) {
                prop_assert!(!(related(&a, &b) && lookalike(&a, &b)));
            }
        }

        #[test]
        fn one_letter(word in "[a-z]{5,12}", at in 0usize..5, letter in "[a-z]") {
            let mut other = word.clone();
            other.insert_str(at, &letter);
            prop_assert!(one_apart(&word, &other) && one_apart(&other, &word));
            prop_assert!(!one_apart(&word, &word));
        }
    }
}
