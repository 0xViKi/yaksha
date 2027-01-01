//! Reading JSON strings without leaving copies behind.
//!
//! When a string has escapes, such as a line break, `serde_json` rebuilds it in a buffer that it
//! frees without wiping. Here the raw text is borrowed and unescaped into the final string.

use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, Error};
use serde_json::value::RawValue;
use zeroize::Zeroizing;

use crate::model::ItemId;

/// A value read from JSON, whose strings did not pass through an unwiped buffer.
pub(crate) struct Wiped<T>(pub(crate) T);

impl<'de> Deserialize<'de> for Wiped<String> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = <&'de RawValue>::deserialize(deserializer)?;
        let mut text = unescape(raw.get()).ok_or_else(|| D::Error::custom("not a text"))?;
        Ok(Self(std::mem::take(&mut *text)))
    }
}

impl<'de> Deserialize<'de> for Wiped<Zeroizing<String>> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Wiped::<String>::deserialize(deserializer).map(|text| Self(Zeroizing::new(text.0)))
    }
}

impl<'de> Deserialize<'de> for Wiped<Vec<String>> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let texts = Vec::<Wiped<String>>::deserialize(deserializer)?;
        Ok(Self(texts.into_iter().map(|text| text.0).collect()))
    }
}

impl<'de> Deserialize<'de> for Wiped<BTreeMap<ItemId, Vec<String>>> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let lists = BTreeMap::<ItemId, Wiped<Vec<String>>>::deserialize(deserializer)?;
        Ok(Self(lists.into_iter().map(|(id, texts)| (id, texts.0)).collect()))
    }
}

/// Reads one JSON string, including its quotes.
fn unescape(json: &str) -> Option<Zeroizing<String>> {
    let mut rest = json.strip_prefix('"')?.strip_suffix('"')?;
    // An escape is never shorter than what it stands for, so this never has to grow.
    let mut out = Zeroizing::new(String::with_capacity(rest.len()));
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let kind = *rest.as_bytes().get(at + 1)?;
        rest = rest.get(at + 2..)?;
        out.push(match kind {
            b'"' => '"',
            b'\\' => '\\',
            b'/' => '/',
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = hex4(&mut rest)?;
                if (0xD800..0xDC00).contains(&first) {
                    rest = rest.strip_prefix("\\u")?;
                    let second = hex4(&mut rest)?.checked_sub(0xDC00).filter(|s| *s < 0x400)?;
                    char::from_u32(0x1_0000 + ((first - 0xD800) << 10) + second)?
                } else {
                    char::from_u32(first)?
                }
            }
            _ => return None,
        });
    }
    out.push_str(rest);
    Some(out)
}

fn hex4(rest: &mut &str) -> Option<u32> {
    let digits = rest.get(..4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    *rest = &rest[4..];
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn read(json: &str) -> Option<String> {
        serde_json::from_str::<Wiped<String>>(json).ok().map(|text| text.0)
    }

    proptest! {
        #[test]
        fn agrees_with_serde_json(text in any::<String>(), escape_all in any::<bool>()) {
            let json = if escape_all {
                let units = text.encode_utf16().map(|unit| format!("\\u{unit:04X}"));
                format!("\"{}\"", units.collect::<String>())
            } else {
                serde_json::to_string(&text).unwrap()
            };
            prop_assert_eq!(read(&json), Some(text));
        }

        #[test]
        fn accepts_exactly_what_serde_json_does(inner in r#"([ab"é]|\\[bfnrtu"/\\x]|[dD][89c][0-9a-f]{2}|00[0-9]{2}){0,8}"#) {
            let json = format!("\"{inner}\"");
            prop_assert_eq!(read(&json), serde_json::from_str::<String>(&json).ok());
        }
    }

    #[test]
    fn other_values_refused() {
        for json in
            ["1", "null", "[]", "{}", "\"", "\"\\ud800\"", "\"\\udc00\"", "\"\\ud800\\u0041\""]
        {
            assert_eq!(read(json), None, "{json}");
        }
        assert_eq!(read(" \"a\\/b\" "), Some("a/b".into()));
    }
}
