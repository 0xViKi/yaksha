//! One-time codes that change with the clock (TOTP, RFC 6238).
//!
//! An item keeps its key as an `otpauth://` link in a concealed field, so the vault needs no new
//! format and other programs can read the key.

use hmac::{Hmac, KeyInit, Mac};
use serde::Serialize;
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use yaksha_vault::Field;
use zeroize::Zeroizing;

use crate::{AppError, page_types};

/// The name of the field that holds the key.
pub(crate) const CODE_FIELD: &str = "one-time code";

const LINK: &str = "otpauth:";
/// The shortest key in characters. Anything shorter is a part of a key, or a code.
const SHORTEST: usize = 8;
const LONGEST: usize = 2048;

page_types! {
    #[derive(Debug, Clone, PartialEq, Eq, Serialize)]
    pub struct CodeView {
        #[cfg_attr(test, ts(type = "string"))]
        pub code: Zeroizing<String>,
        /// Unix seconds at which the next code begins.
        #[cfg_attr(test, ts(type = "number"))]
        pub ends: i64,
        /// Seconds that each code lasts.
        pub period: u32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hash {
    Sha1,
    Sha256,
    Sha512,
}

pub(crate) struct CodeKey {
    secret: Zeroizing<Vec<u8>>,
    hash: Hash,
    digits: u32,
    period: u32,
}

impl CodeKey {
    /// Reads a key as websites show it, or an `otpauth://` link.
    pub(crate) fn parse(text: &str) -> Result<Self, AppError> {
        let text = text.trim();
        if text.len() > LONGEST {
            return Err(AppError::invalid("This is too long for a code key."));
        }
        if starts_with(text, "steam:") {
            return Err(steam());
        }
        if !starts_with(text, LINK) {
            return Ok(Self { secret: base32(text)?, hash: Hash::Sha1, digits: 6, period: 30 });
        }
        let rest = text[LINK.len()..].trim_start_matches('/');
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (kind, label) = path.split_once('/').unwrap_or((path, ""));
        if kind.eq_ignore_ascii_case("hotp") {
            return Err(AppError::invalid(
                "This key counts uses instead of time. Yaksha can't make those codes.",
            ));
        }
        if !kind.eq_ignore_ascii_case("totp") {
            return Err(AppError::invalid("This link isn't for one-time codes."));
        }

        let mut key =
            Self { secret: Zeroizing::default(), hash: Hash::Sha1, digits: 6, period: 30 };
        let mut issuer = decode(label.split([':', '%']).next().unwrap_or_default());
        for (name, value) in query.split('&').filter_map(|part| part.split_once('=')) {
            let value = decode(value);
            match name.to_ascii_lowercase().as_str() {
                "secret" => key.secret = base32(&value)?,
                "issuer" => issuer = value,
                "encoder" if value.eq_ignore_ascii_case("steam") => return Err(steam()),
                "algorithm" => {
                    let plain = value.to_ascii_uppercase().replace('-', "");
                    key.hash = match plain.trim_start_matches("HMAC") {
                        "SHA1" => Hash::Sha1,
                        "SHA256" => Hash::Sha256,
                        "SHA512" => Hash::Sha512,
                        _ => return Err(unusual()),
                    };
                }
                "digits" => key.digits = within(&value, 6, 8)?,
                "period" => key.period = within(&value, 15, 120)?,
                _ => {}
            }
        }
        if issuer.eq_ignore_ascii_case("steam") {
            return Err(steam());
        }
        if key.secret.is_empty() {
            return Err(AppError::invalid("This link has no key in it. Copy the whole link."));
        }
        Ok(key)
    }

    /// The code at this time, in Unix seconds.
    pub(crate) fn code_at(&self, unix: i64) -> CodeView {
        let period = i64::from(self.period);
        let step = unix.max(0) / period;
        let counter = step.to_be_bytes();
        let digest = match self.hash {
            Hash::Sha1 => hmac::<Hmac<Sha1>>(&self.secret, &counter),
            Hash::Sha256 => hmac::<Hmac<Sha256>>(&self.secret, &counter),
            Hash::Sha512 => hmac::<Hmac<Sha512>>(&self.secret, &counter),
        };
        // RFC 4226, 5.3: the last four bits say where to read 31 bits.
        let at = digest.last().map_or(0, |last| usize::from(last & 15));
        let number = digest[at..at + 4].iter().fold(0u32, |all, byte| all << 8 | u32::from(*byte));
        let number = (number & 0x7fff_ffff) % 10u32.pow(self.digits);
        CodeView {
            code: Zeroizing::new(format!("{number:0width$}", width = self.digits as usize)),
            ends: (step + 1) * period,
            period: self.period,
        }
    }
}

/// What an item keeps for this text: the link itself, or one made from a typed key.
pub(crate) fn link_for(
    text: &str,
    title: &str,
    username: &str,
) -> Result<Zeroizing<String>, AppError> {
    CodeKey::parse(text)?;
    let text = text.trim();
    if starts_with(text, LINK) {
        return Ok(Zeroizing::new(text.into()));
    }
    let (title, secret) = (encode(title.trim()), Zeroizing::new(letters(text).collect::<String>()));
    let name = encode(username.trim());
    let label = if name.is_empty() { title.clone() } else { format!("{title}:{name}") };
    Ok(Zeroizing::new(format!("otpauth://totp/{label}?secret={}&issuer={title}", *secret)))
}

/// The key of an item, if it has one that works.
pub(crate) fn key_of(fields: &[Field]) -> Option<CodeKey> {
    fields
        .iter()
        .filter(|field| holds_key(field))
        .find_map(|field| CodeKey::parse(&field.value).ok())
}

pub(crate) fn holds_key(field: &Field) -> bool {
    field.concealed && field.name == CODE_FIELD && !field.value.is_empty()
}

fn hmac<M: Mac + KeyInit>(secret: &[u8], counter: &[u8]) -> Zeroizing<Vec<u8>> {
    let mut mac = <M as KeyInit>::new_from_slice(secret).expect("HMAC takes keys of any length");
    mac.update(counter);
    Zeroizing::new(mac.finalize().into_bytes().to_vec())
}

fn starts_with(text: &str, start: &str) -> bool {
    text.get(..start.len()).is_some_and(|begin| begin.eq_ignore_ascii_case(start))
}

fn within(text: &str, least: u32, most: u32) -> Result<u32, AppError> {
    text.parse().ok().filter(|n| (least..=most).contains(n)).ok_or_else(unusual)
}

fn steam() -> AppError {
    AppError::invalid("Steam has codes of its own kind. Yaksha can't make them.")
}

fn unusual() -> AppError {
    AppError::invalid(
        "Yaksha can't make this kind of code. It makes 6 to 8 digits that last 15 to 120 seconds.",
    )
}

/// The letters of a key, without the spaces, dashes and padding that websites add.
fn letters(text: &str) -> impl Iterator<Item = char> + '_ {
    let text = text.trim().trim_end_matches('=');
    text.chars().filter(|c| !c.is_whitespace() && *c != '-').map(|c| c.to_ascii_uppercase())
}

fn base32(text: &str) -> Result<Zeroizing<Vec<u8>>, AppError> {
    let count = letters(text).count();
    // Room for everything at once, so that no part of the key stays behind in freed memory.
    let mut bytes = Zeroizing::new(Vec::with_capacity(count));
    let (mut held, mut bits) = (0u32, 0);
    for letter in letters(text) {
        let value = match letter {
            'A'..='Z' => letter as u32 - 'A' as u32,
            '2'..='7' => letter as u32 - '2' as u32 + 26,
            _ => {
                return Err(AppError::invalid(
                    "That isn't a code key. A key has only the letters A to Z and the digits 2 to 7. \
                     Enter the key that the website shows, not the 6 digits.",
                ));
            }
        };
        held = (held << 5 | value) & 0xfff;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    // These lengths can't come from whole bytes.
    if count < SHORTEST || matches!(count % 8, 1 | 3 | 6) {
        return Err(AppError::invalid("A part of the code key is missing. Copy all of it."));
    }
    Ok(bytes)
}

/// Undoes percent signs, as far as they are valid.
fn decode(text: &str) -> Zeroizing<String> {
    let mut bytes = Zeroizing::new(Vec::with_capacity(text.len()));
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let hex = after.get(..2).filter(|_| *first == b'%');
        let byte = hex.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        bytes.push(byte.unwrap_or(*first));
        rest = if byte.is_some() { &after[2..] } else { after };
    }
    Zeroizing::new(String::from_utf8_lossy(&bytes).into_owned())
}

fn encode(text: &str) -> String {
    let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte);
    text.bytes()
        .map(|byte| if plain(byte) { char::from(byte).to_string() } else { format!("%{byte:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples' key `1234567890…`, as long as each hash wants it.
    fn example(algorithm: &str, letters: &str) -> CodeKey {
        CodeKey::parse(&format!(
            "otpauth://totp/Example?secret={letters}&algorithm={algorithm}&digits=8"
        ))
        .unwrap()
    }

    #[test]
    fn examples_of_rfc_6238() {
        let sha1 = example("SHA1", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        let sha256 = example("SHA256", "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZA====");
        let sha512 = example(
            "SHA512",
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQGEZDGNA",
        );
        for (time, one, two, three) in [
            (59, "94287082", "46119246", "90693936"),
            (1_111_111_109, "07081804", "68084774", "25091201"),
            (1_111_111_111, "14050471", "67062674", "99943326"),
            (1_234_567_890, "89005924", "91819424", "93441116"),
            (2_000_000_000, "69279037", "90698825", "38618901"),
            (20_000_000_000, "65353130", "77737706", "47863826"),
        ] {
            let codes = [&sha1, &sha256, &sha512].map(|key| key.code_at(time).code.to_string());
            assert_eq!(codes, [one, two, three], "{time}");
        }
    }

    #[test]
    fn digits_and_periods() {
        let key = CodeKey::parse("otpauth://totp/A?secret=JBSWY3DPEHPK3PXP&period=60&digits=7");
        let view = key.unwrap().code_at(1_000_000_030);
        assert_eq!((view.code.len(), view.ends, view.period), (7, 1_000_000_080, 60));
        for bad in ["digits=5", "digits=9", "period=14", "period=121", "period=x", "algorithm=MD5"]
        {
            let link = format!("otpauth://totp/A?secret=JBSWY3DPEHPK3PXP&{bad}");
            assert!(refused(&link).contains("can't make this kind"), "{bad}");
        }
    }

    #[test]
    fn typed_keys() {
        let plain = CodeKey::parse("JBSWY3DPEHPK3PXP").unwrap();
        for typed in ["jbsw y3dp ehpk 3pxp", " JBSW-Y3DP-EHPK-3PXP\n", "JBSWY3DPEHPK3PXP===="] {
            assert_eq!(*CodeKey::parse(typed).unwrap().secret, *plain.secret, "{typed}");
        }
        assert_eq!(**plain.secret, *b"Hello!\xde\xad\xbe\xef");
    }

    #[test]
    fn what_is_not_a_key() {
        assert!(refused("492 039").contains("not the 6 digits"));
        assert!(refused("JBSWY3DPEHPK3PX8").contains("letters A to Z"));
        assert!(refused("JBSWY3DPEHPK3PXPA").contains("missing"));
        assert!(refused("JBSW").contains("missing"));
        assert!(refused("").contains("missing"));
        assert!(refused(&"A".repeat(4000)).contains("too long"));
        assert!(refused("otpauth://totp/A?issuer=B").contains("no key"));
        assert!(refused("otpauth://hotp/A?secret=JBSWY3DPEHPK3PXP&counter=1").contains("counts"));
        assert!(refused("otpauth-migration://offline?data=CjEK").contains("letters A to Z"));
        for steam in [
            "steam://JBSWY3DPEHPK3PXP",
            "otpauth://totp/Steam:robin?secret=JBSWY3DPEHPK3PXP",
            "otpauth://totp/A?secret=JBSWY3DPEHPK3PXP&issuer=Steam",
            "otpauth://totp/A?secret=JBSWY3DPEHPK3PXP&encoder=steam",
        ] {
            assert!(refused(steam).contains("Steam"), "{steam}");
        }
        // Cutting text inside a letter must not panic.
        assert!(refused("otpaut\u{00e9}\u{00e9}").contains("letters A to Z"));
        assert!(refused("otpauth://totp/A?secret=%E9%").contains("letters A to Z"));
    }

    #[test]
    fn links() {
        let made = link_for("jbsw y3dp ehpk 3pxp", "Tea & Co", "robin@example.test").unwrap();
        let wanted = "otpauth://totp/Tea%20%26%20Co:robin%40example.test\
                      ?secret=JBSWY3DPEHPK3PXP&issuer=Tea%20%26%20Co";
        assert_eq!(*made, wanted);
        assert_eq!(*link_for(&made, "Other", "").unwrap(), wanted, "a link stays as it is");
        assert_eq!(
            CodeKey::parse(&made).unwrap().code_at(0),
            CodeKey::parse("JBSWY3DPEHPK3PXP").unwrap().code_at(0)
        );
    }

    proptest::proptest! {
        /// A page can hold any link, and the user may copy it into an item.
        #[test]
        fn nothing_makes_it_panic(link in "(otpauth://totp/)?\\PC{0,20}[?]?(secret=[A-Z2-7]{0,40})?&?\\PC{0,30}") {
            if let Ok(key) = CodeKey::parse(&link) {
                let code = key.code_at(i64::MAX - 200).code;
                proptest::prop_assert!((6..=8).contains(&code.len()));
            }
        }
    }

    fn refused(text: &str) -> String {
        CodeKey::parse(text).err().expect(text).message
    }
}
