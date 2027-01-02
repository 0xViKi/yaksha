//! New passwords, passphrases and seed phrases, and an estimate of how hard a password is to guess.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use yaksha_crypto::random_bytes;
use zeroize::Zeroizing;

use crate::{AppError, page_types};

/// See `data/README.md` for where the words come from.
const WORDS: &str = include_str!("../data/eff-large-words.txt");
const SEED_WORDS: &str = include_str!("../data/bip39-english.txt");

/// Own words are short, because they only help the memory.
const OWN_WORDS: usize = 5;
const OWN_WORD_LENGTH: usize = 30;
const TYPED_CHARACTERS: usize = 200;
/// Characters that are easily taken for another one, on a screen or on paper.
const LOOK_ALIKES: &str = "0O1lI|5S8B2Z6Gοκνρυχι×¦";

page_types! {
    #[derive(Debug, Clone, Deserialize)]
    #[serde(tag = "mode", rename_all = "snake_case")]
    #[cfg_attr(test, derive(Serialize))]
    pub enum GeneratorOptions {
        Characters {
            length: usize,
            groups: Vec<Group>,
            /// More characters to use.
            own: String,
            never: String,
            /// Leaves out characters that look like another one.
            look: bool,
            /// Uses every chosen group at least once.
            every: bool,
        },
        Words {
            /// Random ones. Own words come on top.
            words: usize,
            own: Vec<String>,
            separator: String,
            letters: LetterCase,
            number: bool,
        },
        Seed { words: usize, letters: LetterCase },
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Group {
        Lower,
        Upper,
        Digits,
        /// The ones that most websites take.
        Symbols,
        Logo,
        Punct,
        Quote,
        Slash,
        Math,
        Brace,
        Latin,
        Greek,
        Currency,
        Space,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum LetterCase {
        Lower,
        Upper,
        Title,
        Mixed,
    }

    #[derive(Serialize)]
    pub struct Generated {
        #[cfg_attr(test, ts(type = "string"))]
        pub text: Zeroizing<String>,
        /// How many equally likely results there are, as a power of two. Own words and letter case
        /// are not counted.
        pub bits: u32,
        pub strength: Strength,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
    #[serde(rename_all = "snake_case")]
    pub enum Strength {
        VeryWeak,
        Weak,
        Fair,
        Strong,
        VeryStrong,
    }
}

impl Group {
    /// Only the symbols are also in other groups.
    const fn characters(self) -> &'static str {
        match self {
            Self::Lower => "abcdefghijklmnopqrstuvwxyz",
            Self::Upper => "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
            Self::Digits => "0123456789",
            Self::Symbols => "!#$%&*+-=?@^_~",
            Self::Logo => "#$%&@^`~",
            Self::Punct => ".,:;",
            Self::Quote => "\"'",
            Self::Slash => "\\/|_-",
            Self::Math => "<>*+!?=",
            Self::Brace => "{[()]}",
            // The printable upper half of Latin-1, without the soft hyphen and what is currency.
            Self::Latin => {
                "¡¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞßàáâãäåæçèéêëìíîïðñòóôõö÷øùúûüýþÿ"
            }
            Self::Greek => "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩ",
            Self::Currency => "€£¥¢¤₹₩₿",
            Self::Space => " ",
        }
    }
}

pub fn generate(options: &GeneratorOptions) -> Result<Generated, AppError> {
    let (text, bits) = match options {
        GeneratorOptions::Characters { length, groups, own, never, look, every } => {
            if !(4..=128).contains(length) {
                return Err(AppError::invalid("Choose from 4 to 128 characters."));
            }
            if [own, never].iter().any(|typed| typed.chars().count() > TYPED_CHARACTERS) {
                return Err(AppError::invalid("Type up to 200 characters."));
            }
            let never = format!("{never}{}", if *look { LOOK_ALIKES } else { "" });
            let (groups, own) = pool(groups, own, &never);
            if groups.is_empty() && own.is_empty() {
                return Err(AppError::invalid("Choose at least one type of characters."));
            }
            if *every && groups.len() > *length {
                return Err(AppError::invalid(
                    "It is too short for every chosen type. Make it longer, or choose fewer.",
                ));
            }
            characters(*length, &groups, &own, *every)?
        }
        GeneratorOptions::Words { words: count, own, separator, letters, number } => {
            if !(3..=20).contains(count) {
                return Err(AppError::invalid("Choose from 3 to 20 words."));
            }
            if separator.chars().count() > 3 || separator.chars().any(char::is_control) {
                return Err(AppError::invalid("Use a separator of up to 3 characters."));
            }
            let own: Vec<&str> = own.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).collect();
            let fits = |w: &&str| w.chars().count() <= OWN_WORD_LENGTH && !w.contains(is_unseen);
            if own.len() > OWN_WORDS || !own.iter().all(fits) {
                return Err(AppError::invalid("Use up to 5 own words of up to 30 letters."));
            }
            words(*count, &own, separator, *letters, *number)?
        }
        GeneratorOptions::Seed { words: count, letters } => {
            if !matches!(count, 12 | 15 | 18 | 21 | 24) {
                return Err(AppError::invalid("Choose 12, 15, 18, 21 or 24 words."));
            }
            let mut entropy = Zeroizing::new([0; 32]);
            let entropy = &mut entropy[..count / 3 * 4];
            random_bytes(entropy)?;
            (join(&seed_words(entropy), " ", *letters)?, entropy.len() as f64 * 8.0)
        }
    };
    let strength = match bits as u32 {
        0..40 => Strength::VeryWeak,
        40..50 => Strength::Weak,
        50..60 => Strength::Fair,
        60..80 => Strength::Strong,
        _ => Strength::VeryStrong,
    };
    Ok(Generated { text, bits: bits as u32, strength })
}

/// What is left of each group, and of the own characters. Every character is there only once.
fn pool(groups: &[Group], own: &str, never: &str) -> (Vec<Vec<char>>, Vec<char>) {
    let mut seen: Vec<char> = never.chars().collect();
    let mut fresh = |characters: &str| {
        let mut found = vec![];
        for c in characters.chars().filter(|c| !is_unseen(*c)) {
            if !seen.contains(&c) {
                seen.push(c);
                found.push(c);
            }
        }
        found
    };
    let groups = groups.iter().map(|group| fresh(group.characters()));
    let groups: Vec<Vec<char>> = groups.filter(|found| !found.is_empty()).collect();
    (groups, fresh(own))
}

/// Characters that cannot be seen, or only together with the one before them. Nobody could type
/// such a password back.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || c.is_whitespace() && c != ' '
        || matches!(c,
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}'
            | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{2800}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffd}' | '\u{e0000}'..='\u{e0fff}'
            // Combining marks.
            | '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}'
            // Private use, which looks different on every computer.
            | '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{10ffff}')
}

/// Draws evenly from all passwords that are possible. With `every`, those are the ones with a
/// character of each group.
fn characters(
    length: usize,
    groups: &[Vec<char>],
    own: &[char],
    every: bool,
) -> Result<(Zeroizing<String>, f64), AppError> {
    let needed = if every { groups } else { &[] };
    let all: Vec<char> = groups.iter().flatten().chain(own).copied().collect();
    let sizes: Vec<usize> = needed.iter().map(Vec::len).collect();
    let shares = shares(length, &sizes, all.len());
    // The needed groups that are not used yet, one bit for each.
    let mut missing = (1 << needed.len()) - 1;
    let bits = length as f64 * (all.len() as f64).log2() + shares[length][missing].log2();
    let mut text = Zeroizing::new(String::with_capacity(length * 4));
    for left in (0..length).rev() {
        let is_missing = |i: &usize| missing >> i & 1 == 1;
        let waits = |c: &char| (0..needed.len()).any(|i| is_missing(&i) && needed[i].contains(c));
        let used: Vec<char> = all.iter().copied().filter(|c| !waits(c)).collect();
        // Which group comes next, by how many passwords go on from there. Then any character of it.
        let mut choices: Vec<(&[char], usize)> = vec![(&used, missing)];
        choices.extend(
            (0..needed.len()).filter(is_missing).map(|i| (&*needed[i], missing & !(1 << i))),
        );
        let weight = |(from, next): &(&[char], usize)| from.len() as f64 * shares[left][*next];
        choices.retain(|choice| weight(choice) > 0.0);
        let mut at = random_share()? * choices.iter().map(weight).sum::<f64>();
        // Rounding may leave a little over, which then belongs to the last one.
        let mut chosen = choices.len() - 1;
        for (i, choice) in choices.iter().enumerate() {
            if at < weight(choice) {
                chosen = i;
                break;
            }
            at -= weight(choice);
        }
        let (from, next) = choices[chosen];
        text.push(from[random_below(from.len())?]);
        missing = next;
    }
    Ok((text, bits))
}

/// For each length and each set of missing groups, which share of all texts has every one of them.
fn shares(length: usize, sizes: &[usize], all: usize) -> Vec<Vec<f64>> {
    let sets = 1 << sizes.len();
    let mut shares = vec![vec![0.0; sets]];
    shares[0][0] = 1.0;
    for n in 0..length {
        let before = &shares[n];
        let share = |missing: usize| {
            let groups = (0..sizes.len()).filter(|i| missing >> i & 1 == 1);
            let (taken, sum) = groups.fold((0, 0.0), |(taken, sum), i| {
                (taken + sizes[i], sum + sizes[i] as f64 * before[missing & !(1 << i)])
            });
            (sum + (all - taken) as f64 * before[missing]) / all as f64
        };
        shares.push((0..sets).map(share).collect());
    }
    shares
}

fn words(
    count: usize,
    own: &[&str],
    separator: &str,
    letters: LetterCase,
    number: bool,
) -> Result<(Zeroizing<String>, f64), AppError> {
    let list: Vec<&str> = WORDS.lines().collect();
    let mut bits = count as f64 * (list.len() as f64).log2();
    let mut chosen = Zeroizing::new(vec![]);
    for _ in 0..count {
        chosen.push(Zeroizing::new(list[random_below(list.len())?].to_owned()));
    }
    if number {
        // A 9-letter word and a digit fit without moving to a larger buffer.
        let (at, digit) = (random_below(count)?, random_below(10)?);
        let mut word = Zeroizing::new(String::with_capacity(10));
        word.push_str(&chosen[at]);
        word.push(char::from(b'0' + digit as u8));
        chosen[at] = word;
        bits += 10f64.log2() + (count as f64).log2();
    }
    for word in own {
        let at = random_below(chosen.len() + 1)?;
        chosen.insert(at, Zeroizing::new((*word).to_owned()));
    }
    let chosen: Vec<&str> = chosen.iter().map(|word| word.as_str()).collect();
    Ok((join(&chosen, separator, letters)?, bits))
}

/// The words of BIP-39: 11 bits each, of the random bytes and the start of their hash.
fn seed_words(entropy: &[u8]) -> Vec<&'static str> {
    let list: Vec<&str> = SEED_WORDS.lines().collect();
    let hash = Zeroizing::new(<[u8; 32]>::from(Sha256::digest(entropy)));
    let bit = |i: usize| {
        let (bytes, i) =
            if i < entropy.len() * 8 { (entropy, i) } else { (&hash[..], i - entropy.len() * 8) };
        usize::from(bytes[i / 8] >> (7 - i % 8) & 1)
    };
    let word = |w: usize| (w * 11..w * 11 + 11).fold(0, |number, i| number << 1 | bit(i));
    (0..entropy.len() / 4 * 3).map(|w| list[word(w)]).collect()
}

fn join(words: &[&str], between: &str, letters: LetterCase) -> Result<Zeroizing<String>, AppError> {
    let size: usize = words.iter().map(|word| word.len() + between.len()).sum();
    // Changing the case can make a letter longer, but never more than three times.
    let mut text = Zeroizing::new(String::with_capacity(size * 3));
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            text.push_str(between);
        }
        for (at, c) in word.chars().enumerate() {
            let capital = match letters {
                LetterCase::Lower => false,
                LetterCase::Upper => true,
                LetterCase::Title => at == 0,
                LetterCase::Mixed => random_below(2)? == 1,
            };
            if capital { text.extend(c.to_uppercase()) } else { text.extend(c.to_lowercase()) }
        }
    }
    Ok(text)
}

/// An even choice from `0..limit`, without the bias of a plain remainder.
fn random_below(limit: usize) -> Result<usize, AppError> {
    let limit = limit as u32;
    let usable = u32::MAX - u32::MAX % limit;
    loop {
        let mut bytes = [0; 4];
        random_bytes(&mut bytes)?;
        let value = u32::from_le_bytes(bytes);
        if value < usable {
            return Ok((value % limit) as usize);
        }
    }
}

/// Evenly from 0 to just below 1.
fn random_share() -> Result<f64, AppError> {
    let mut bytes = [0; 8];
    random_bytes(&mut bytes)?;
    Ok((u64::from_le_bytes(bytes) >> 11) as f64 / (1u64 << 53) as f64)
}

/// Estimates how hard a password that someone typed is to guess. It is a hint, not a promise.
pub fn strength(password: &str) -> Strength {
    // The estimate slows down sharply with length, and long passwords need no estimate.
    let end = password.char_indices().nth(64).map_or(password.len(), |(at, _)| at);
    match u8::from(zxcvbn::zxcvbn(&password[..end], &[]).score()) {
        0 => Strength::VeryWeak,
        1 => Strength::Weak,
        2 => Strength::Fair,
        3 => Strength::Strong,
        _ => Strength::VeryStrong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: [Group; 4] = [Group::Lower, Group::Upper, Group::Digits, Group::Symbols];
    const FINE: [Group; 13] = [
        Group::Lower,
        Group::Upper,
        Group::Digits,
        Group::Logo,
        Group::Punct,
        Group::Quote,
        Group::Slash,
        Group::Math,
        Group::Brace,
        Group::Latin,
        Group::Greek,
        Group::Currency,
        Group::Space,
    ];

    fn from(length: usize, groups: &[Group], own: &str, never: &str) -> GeneratorOptions {
        GeneratorOptions::Characters {
            length,
            groups: groups.into(),
            own: own.into(),
            never: never.into(),
            look: false,
            every: true,
        }
    }

    fn loose(mut options: GeneratorOptions, leave_out: bool) -> GeneratorOptions {
        if let GeneratorOptions::Characters { look, every, .. } = &mut options {
            (*look, *every) = (leave_out, false);
        }
        options
    }

    fn phrase(words: usize, own: &[&str], letters: LetterCase, number: bool) -> GeneratorOptions {
        let own = own.iter().map(|&word| word.into()).collect();
        GeneratorOptions::Words { words, own, separator: " ".into(), letters, number }
    }

    fn is_in(group: Group) -> impl Fn(char) -> bool {
        move |c| group.characters().contains(c)
    }

    #[test]
    fn passwords_have_every_chosen_group() {
        for (length, groups) in [(4, &BASIC[..]), (8, &BASIC), (13, &FINE), (20, &FINE)] {
            for _ in 0..100 {
                let text = generate(&from(length, groups, "", "0O1Il")).unwrap().text;
                assert_eq!(text.chars().count(), length);
                assert!(groups.iter().all(|group| text.contains(is_in(*group))), "{}", &*text);
                assert!(!text.contains(|c| "0O1Il".contains(c)));
            }
        }
        assert!(generate(&from(12, &FINE, "", "")).is_err());
        assert!(generate(&loose(from(12, &FINE, "", ""), false)).is_ok());
    }

    #[test]
    fn groups_are_separate_and_visible() {
        let all: Vec<char> = FINE.iter().flat_map(|group| group.characters().chars()).collect();
        for (i, c) in all.iter().enumerate() {
            assert!(!all[..i].contains(c), "{c} is there twice");
            assert!(!is_unseen(*c), "{:x}", *c as u32);
        }
        // All of printable ASCII, and of Latin-1 apart from the soft hyphen and the hard space.
        assert!((' '..='~').all(|c| all.contains(&c)));
        assert!(('\u{a1}'..='\u{ff}').all(|c| all.contains(&c) != (c == '\u{ad}')));
        for group in FINE.iter().chain(&BASIC) {
            let made = generate(&from(20, &[*group], "", "")).unwrap();
            assert!(made.text.chars().all(is_in(*group)));
            assert_eq!(made.text.chars().count(), 20);
        }
    }

    #[test]
    fn groups_are_only_forced_when_asked() {
        // A space is a single character among hundreds.
        let options = loose(from(8, &FINE, "", ""), true);
        let made: Vec<_> = (0..3000).map(|_| generate(&options).unwrap().text).collect();
        for group in FINE {
            let with = made.iter().filter(|text| text.contains(is_in(group))).count();
            assert!(with > 0 && with < made.len(), "{group:?} in {with}");
        }
        assert!(!made.iter().any(|text| text.contains(|c| LOOK_ALIKES.contains(c))));
    }

    #[test]
    fn typed_characters_count_once_and_must_be_visible() {
        let typed = "★★1#\u{200b}\u{ad}\n\u{301}ñ";
        let chosen = [Group::Digits, Group::Digits, Group::Symbols, Group::Logo];
        let (groups, own) = pool(&chosen, typed, "9ñ");
        let groups: Vec<String> = groups.iter().map(|group| group.iter().collect()).collect();
        assert_eq!(groups, ["012345678", "!#$%&*+-=?@^_~", "`"]);
        assert_eq!(own, ['★']);
        let bits = generate(&from(10, &[], "ab", "")).unwrap().bits;
        assert_eq!(bits, 10);
    }

    #[test]
    fn bits_count_the_possible_results() {
        // Two letters or digits with at least one of each: 36² - 26² - 10² = 520.
        assert!((shares(2, &[26, 10], 36)[2][3] * 1296.0 - 520.0).abs() < 1e-9);
        assert_eq!(generate(&from(20, &BASIC, "", "")).unwrap().strength, Strength::VeryStrong);
        for letters in [LetterCase::Lower, LetterCase::Mixed] {
            assert_eq!(generate(&phrase(5, &["tiger"], letters, false)).unwrap().bits, 64);
        }
    }

    /// Three characters from "ab", "1" and "x", with at least one of the first two groups.
    #[test]
    fn every_possible_password_is_equally_likely() {
        let (groups, own) = ([vec!['a', 'b'], vec!['1']], ['x']);
        let mut counts = std::collections::BTreeMap::new();
        for _ in 0..30_000 {
            let (text, bits) = characters(3, &groups, &own, true).unwrap();
            *counts.entry(text.to_string()).or_insert(0u32) += 1;
            assert!((bits - 30f64.log2()).abs() < 1e-9);
        }
        // 4³ - 2³ - 3³ + 1 = 30 of them, each about 1000 times. Six standard deviations.
        assert_eq!(counts.len(), 30);
        assert!(counts.values().all(|n| n.abs_diff(1000) < 190), "{counts:?}");
    }

    #[test]
    fn phrases_use_the_list_and_own_words() {
        assert_eq!(WORDS.lines().count(), 7776);
        assert_eq!(WORDS.lines().map(str::len).max(), Some(9));
        for _ in 0..50 {
            let options = phrase(6, &["Monsoon", "straße"], LetterCase::Title, true);
            let text = generate(&options).unwrap().text;
            let words: Vec<&str> = text.split(' ').collect();
            assert_eq!(words.len(), 8);
            assert!(words.contains(&"Monsoon") && words.contains(&"Straße"));
            assert_eq!(text.chars().filter(char::is_ascii_digit).count(), 1);
            for word in words {
                assert!(word.starts_with(char::is_uppercase));
                let word = word.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
                // Four words have a hyphen, such as "t-shirt".
                assert!(
                    ["monsoon", "straße"].contains(&&*word) || WORDS.lines().any(|w| w == word)
                );
            }
        }
    }

    #[test]
    fn letter_cases() {
        let join = |letters| join(&["one", "two-three"], "_", letters).unwrap().to_string();
        assert_eq!(join(LetterCase::Lower), "one_two-three");
        assert_eq!(join(LetterCase::Upper), "ONE_TWO-THREE");
        assert_eq!(join(LetterCase::Title), "One_Two-three");
        let mixed = (0..20).map(|_| join(LetterCase::Mixed)).collect::<Vec<_>>();
        assert!(mixed.iter().all(|text| text.to_lowercase() == "one_two-three"));
        assert!(mixed.iter().any(|text| text != &mixed[0]));
    }

    /// From https://github.com/trezor/python-mnemonic/blob/master/vectors.json, which BIP-39 names.
    #[test]
    fn seed_phrases_match_the_published_ones() {
        let hash = Sha256::digest(SEED_WORDS.as_bytes());
        assert_eq!(hash[..4], [0x2f, 0x5e, 0xed, 0x53]);
        let examples = [
            (
                "00000000000000000000000000000000",
                "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about",
            ),
            (
                "7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f7f",
                "legal winner thank year wave sausage worth useful legal winner thank yellow",
            ),
            (
                "808080808080808080808080808080808080808080808080",
                "letter advice cage absurd amount doctor acoustic avoid letter advice cage absurd amount doctor acoustic avoid letter always",
            ),
            (
                "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                "zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo zoo vote",
            ),
            (
                "f30f8c1da665478f49b001d94c5fc452",
                "vessel ladder alter error federal sibling chat ability sun glass valve picture",
            ),
            (
                "f585c11aec520db57dd353c69554b21a89b20fb0650966fa0a9d6f74fd989d8f",
                "void come effort suffer camp survey warrior heavy shoot primary clutch crush open amazing screen patrol group space point ten exist slush involve unfold",
            ),
        ];
        for (entropy, words) in examples {
            let byte = |i: usize| u8::from_str_radix(&entropy[i..i + 2], 16).unwrap();
            let entropy: Vec<u8> = (0..entropy.len()).step_by(2).map(byte).collect();
            assert_eq!(seed_words(&entropy).join(" "), words);
        }
    }

    #[test]
    fn seed_phrases_have_a_correct_checksum() {
        let list: Vec<&str> = SEED_WORDS.lines().collect();
        for (words, bits) in [(12, 128), (15, 160), (18, 192), (21, 224), (24, 256)] {
            let options = GeneratorOptions::Seed { words, letters: LetterCase::Lower };
            let made = generate(&options).unwrap();
            assert_eq!(made.bits, bits);
            let numbers = made.text.split(' ').map(|w| list.iter().position(|l| *l == w).unwrap());
            let text: String = numbers.map(|number| format!("{number:011b}")).collect();
            let (entropy, check) = text.split_at(bits as usize);
            let byte = |i: usize| u8::from_str_radix(&entropy[i..i + 8], 2).unwrap();
            let entropy: Vec<u8> = (0..entropy.len()).step_by(8).map(byte).collect();
            assert!(format!("{:08b}", Sha256::digest(&entropy)[0]).starts_with(check));
        }
    }

    #[test]
    fn choices_are_even() {
        let mut counts = [0u32; 10];
        for _ in 0..100_000 {
            counts[random_below(10).unwrap()] += 1;
        }
        // Six standard deviations, so a fair generator fails about once in 50 million runs.
        assert!(counts.iter().all(|c| c.abs_diff(10_000) < 570), "{counts:?}");
    }

    #[test]
    fn impossible_options_are_refused() {
        let refused =
            |options: GeneratorOptions| assert!(generate(&options).is_err(), "{options:?}");
        refused(from(20, &[], "", ""));
        refused(from(20, &[], "\u{200b}", ""));
        refused(from(20, &[Group::Digits], "", "0123456789"));
        refused(from(3, &BASIC, "", ""));
        refused(from(129, &BASIC, "", ""));
        refused(phrase(2, &[], LetterCase::Lower, false));
        refused(phrase(21, &[], LetterCase::Lower, false));
        refused(phrase(4, &["a"; 6], LetterCase::Lower, false));
        refused(phrase(4, &["two\nlines"], LetterCase::Lower, false));
        for words in [0, 11, 13, 25] {
            refused(GeneratorOptions::Seed { words, letters: LetterCase::Lower });
        }
    }

    /// One character is left of each basic group, among many others.
    #[test]
    fn the_hardest_choices_are_quick() {
        let never = "abcdefghijklmnopqrstuvwxyABCDEFGHIJKLMNOPQRSTUVWXY012345678!#$%&*+-=?@^_";
        let started = std::time::Instant::now();
        generate(&from(13, &FINE, "", never)).unwrap();
        generate(&from(128, &FINE, "", "")).unwrap();
        assert!(started.elapsed().as_secs() < 3);
    }

    #[test]
    fn strength_is_an_estimate() {
        assert!(strength("password1234") <= Strength::Weak);
        assert!(strength("violet heron rides 42 trams") >= Strength::Strong);
        assert!(strength(&"é".repeat(5000)) <= Strength::VeryStrong);
    }
}
