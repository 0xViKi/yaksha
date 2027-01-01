//! Showing a new recovery key and checking that the user has it.

use serde::Serialize;
use zeroize::Zeroizing;

use crate::page_types;

page_types! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum KeyPurpose {
        /// A new vault.
        Create,
        /// The old recovery key was used because the password was forgotten.
        Recover,
        /// Someone else may know the password or the recovery key.
        Replace,
    }

    /// A new recovery key that the user has not confirmed yet.
    #[derive(Serialize)]
    pub struct PendingKey {
        pub purpose: KeyPurpose,
        pub vault_name: String,
        /// 14 groups of 4 characters, with dashes.
        #[cfg_attr(test, ts(type = "string"))]
        pub key: Zeroizing<String>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum GroupCheck {
        Right,
        Wrong,
        Unfinished,
    }

    /// How much of the typed key is right, group by group.
    #[derive(Debug, PartialEq, Eq, Serialize)]
    pub struct KeyCheck {
        pub groups: Vec<GroupCheck>,
        pub complete: bool,
    }
}

const GROUP: usize = 4;

pub(crate) fn check(shown: &str, typed: &str) -> KeyCheck {
    let (shown, typed) = (symbols(shown), symbols(typed));
    let (shown, typed): (Vec<char>, Vec<char>) = (shown.chars().collect(), typed.chars().collect());
    let (shown, typed) = (Zeroizing::new(shown), Zeroizing::new(typed));
    let groups = typed
        .chunks(GROUP)
        .enumerate()
        .map(|(i, group)| match shown.chunks(GROUP).nth(i) {
            Some(expected) if expected == group => GroupCheck::Right,
            Some(expected) if expected.starts_with(group) => GroupCheck::Unfinished,
            _ => GroupCheck::Wrong,
        })
        .collect();
    KeyCheck { groups, complete: *shown == *typed }
}

/// The key without separators, with the letters that stand for digits replaced.
fn symbols(text: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(text.len()));
    out.extend(plain_dashes(text).chars().filter(|c| *c != '-' && !c.is_whitespace()).map(|c| {
        match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        }
    }));
    out
}

/// Word processors replace dashes with typographic ones, which the vault library refuses.
pub(crate) fn plain_dashes(text: &str) -> Zeroizing<String> {
    let mut out = Zeroizing::new(String::with_capacity(text.len()));
    out.extend(text.chars().map(|c| match c {
        '\u{2010}'..='\u{2015}'
        | '\u{2212}'
        | '\u{00ad}'
        | '\u{fe58}'
        | '\u{fe63}'
        | '\u{ff0d}' => '-',
        other => other,
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_show_where_the_mistake_is() {
        use GroupCheck::*;
        let shown = "AB01-CDEF-GH1J";
        assert_eq!(check(shown, "abol cdef").groups, [Right, Right]);
        assert_eq!(check(shown, "AB01-CDXF-GH").groups, [Right, Wrong, Unfinished]);
        assert!(!check(shown, "AB01CDEFGH1").complete);
        assert!(check(shown, "ab01–cdef—ghij").complete);
        assert_eq!(check(shown, "AB01CDEFGH1JK").groups.last(), Some(&Wrong));
    }
}
