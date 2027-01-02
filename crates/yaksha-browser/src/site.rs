//! Which website an address belongs to. Two addresses fit only if scheme, host and port do.

use url::{Host, Url};

/// Longer addresses are cut off by browsers too.
const LONGEST: usize = 2048;

/// A website as a browser separates them, except that `www.` makes no difference.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Site {
    encrypted: bool,
    host: String,
    port: u16,
}

impl Site {
    /// Reads an address as people write it into an item. Without a scheme it means `https`.
    pub fn saved(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.contains("://") { Self::page(text) } else { Self::page(&format!("https://{text}")) }
    }

    /// Reads the address of an open page, as the browser gives it.
    pub fn page(address: &str) -> Option<Self> {
        if address.len() > LONGEST {
            return None;
        }
        let url = Url::parse(address).ok()?;
        let encrypted = match url.scheme() {
            "https" => true,
            "http" => false,
            _ => return None,
        };
        let host = match url.host()? {
            Host::Domain(name) => {
                let bare = name.strip_prefix("www.").filter(|rest| rest.contains('.'));
                bare.unwrap_or(name).to_owned()
            }
            number => number.to_string(),
        };
        Some(Self { encrypted, host, port: url.port_or_known_default()? })
    }

    /// The address to keep in a login.
    pub fn address(&self) -> String {
        format!("{}://{}", if self.encrypted { "https" } else { "http" }, self.name())
    }

    pub(crate) fn host(&self) -> &str {
        &self.host
    }

    pub fn is_encrypted(&self) -> bool {
        self.encrypted
    }

    /// For people to read: the host, and the port if it is an unusual one.
    pub fn name(&self) -> String {
        let usual = if self.encrypted { 443 } else { 80 };
        if self.port == usual { self.host.clone() } else { format!("{}:{}", self.host, self.port) }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Site;

    fn fits(saved: &str, page: &str) -> bool {
        Site::saved(saved).is_some_and(|saved| Some(saved) == Site::page(page))
    }

    #[test]
    fn addresses_that_fit() {
        for (saved, page) in [
            ("https://example.com", "https://example.com/login?next=/a#b"),
            ("https://example.com/old/login", "https://example.com/new"),
            ("example.com", "https://example.com/"),
            ("www.example.com", "https://example.com/"),
            ("example.com", "https://www.example.com/"),
            ("EXAMPLE.com ", "https://example.com/"),
            ("https://example.com:443", "https://example.com/"),
            ("example.com:8443", "https://example.com:8443/"),
            ("http://192.0.2.1", "http://192.0.2.1/"),
            ("http://[2001:db8::1]:8080", "http://[2001:db8::1]:8080/x"),
            ("bücher.example", "https://xn--bcher-kva.example/"),
            ("http://localhost:3000", "http://localhost:3000/"),
            // The part before @ is a name, in saved addresses too.
            ("https://robin@example.com", "https://example.com/"),
        ] {
            assert!(fits(saved, page), "{saved} and {page}");
        }
    }

    #[test]
    fn addresses_that_do_not() {
        for (saved, page) in [
            ("example.com", "http://example.com/"),
            ("http://example.com", "https://example.com/"),
            ("example.com", "https://example.com:8443/"),
            ("example.com", "https://accounts.example.com/"),
            ("accounts.example.com", "https://example.com/"),
            ("example.com", "https://example.com.evil.test/"),
            ("example.com", "https://example.com@evil.test/"),
            ("example.com", "https://evil.test/example.com"),
            ("example.com", "https://evil.test/?https://example.com"),
            ("example.com", "https://evil.test\\@example.com/"),
            ("example.com", "https://evil.test#@example.com/"),
            ("example.com", "https://notexample.com/"),
            ("example.com", "https://example.co/"),
            ("example.com", "https://example.com./"),
            ("example.com", "https://www.www.example.com/"),
            // A Cyrillic letter in the place of the first a.
            ("example.com", "https://ex\u{0430}mple.com/"),
            ("example.com", "https://xn--exmple-4nf.com/"),
            ("example.com", "file:///example.com"),
            ("example.com", "data:text/html,example.com"),
            ("example.com", "javascript://example.com/%0aalert(1)"),
            ("example.com", "about:blank"),
            ("example.com", "blob:https://example.com/1"),
            ("example.com", "moz-extension://example.com/"),
            ("www.com", "https://com/"),
            ("", "https://example.com/"),
            ("my bank", "https://my/"),
            ("*.example.com", "https://a.example.com/"),
        ] {
            assert!(!fits(saved, page), "{saved} and {page}");
        }
        assert_eq!(Site::page(&format!("https://example.com/{}", "a".repeat(3000))), None);
        assert_eq!(Site::page("example.com"), None, "a page always has a scheme");
    }

    #[test]
    fn names() {
        let name = |text| Site::saved(text).unwrap().name();
        assert_eq!(name("https://www.example.com/a"), "example.com");
        assert_eq!(name("http://192.0.2.1:8080"), "192.0.2.1:8080");
        assert_eq!(name("http://example.com"), "example.com");
        for address in ["https://example.com", "http://[2001:db8::1]:8080"] {
            assert_eq!(Site::page(&format!("{address}/a")).unwrap().address(), address);
        }
    }

    proptest! {
        #[test]
        fn nothing_makes_it_panic(text in any::<String>()) {
            let _ = (Site::saved(&text), Site::page(&text));
        }

        /// Whatever a page puts around it, the login of `example.com` goes only to its host.
        #[test]
        fn the_host_decides(before in "[a-z@:./\\\\#?%-]{0,12}", after in "[a-z@:./\\\\#?%-]{0,12}") {
            let page = format!("https://{before}example.com{after}");
            if fits("example.com", &page) {
                let host = url::Url::parse(&page).unwrap().host_str().unwrap().to_owned();
                prop_assert!(host == "example.com" || host == "www.example.com", "{page}");
            }
        }
    }
}
