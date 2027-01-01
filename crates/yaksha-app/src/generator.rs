//! New passwords and passphrases, and an estimate of how hard a password is to guess.

use serde::{Deserialize, Serialize};
use yaksha_crypto::random_bytes;
use zeroize::{Zeroize, Zeroizing};

use crate::{AppError, page_types};

/// See `data/README.md` for where the words come from.
const WORDS: &str = include_str!("../data/eff-large-words.txt");
const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &str = "0123456789";
const SYMBOLS: &str = "!#$%&*+-=?@^_~.:";
const LOOKALIKES: &str = "0O1Il";

page_types! {
    #[derive(Debug, Clone, Deserialize)]
    #[serde(tag = "mode", rename_all = "snake_case")]
    #[cfg_attr(test, derive(Serialize))]
    pub enum GeneratorOptions {
        Password {
            length: usize,
            lower: bool,
            upper: bool,
            digits: bool,
            symbols: bool,
            avoid_lookalikes: bool,
        },
        Passphrase { words: usize, separator: String, capitals: bool, number: bool },
    }

    #[derive(Serialize)]
    pub struct Generated {
        #[cfg_attr(test, ts(type = "string"))]
        pub text: Zeroizing<String>,
        /// How many equally likely results there are, as a power of two.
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

pub fn generate(options: &GeneratorOptions) -> Result<Generated, AppError> {
    let (text, bits) = match options {
        GeneratorOptions::Password { length, lower, upper, digits, symbols, avoid_lookalikes } => {
            let sets = [(lower, LOWER), (upper, UPPER), (digits, DIGITS), (symbols, SYMBOLS)];
            let usable = |c: &char| !avoid_lookalikes || !LOOKALIKES.contains(*c);
            let sets: Vec<Vec<char>> = sets
                .into_iter()
                .filter(|(wanted, _)| **wanted)
                .map(|(_, set)| set.chars().filter(usable).collect())
                .collect();
            if sets.is_empty() {
                return Err(AppError::invalid("Choose at least one kind of character."));
            }
            if !(8..=128).contains(length) {
                return Err(AppError::invalid("Choose a length from 8 to 128."));
            }
            password(*length, &sets)?
        }
        GeneratorOptions::Passphrase { words, separator, capitals, number } => {
            if !(4..=12).contains(words) {
                return Err(AppError::invalid("Choose from 4 to 12 words."));
            }
            if separator.chars().count() > 3 || separator.chars().any(char::is_control) {
                return Err(AppError::invalid("Use a separator of up to 3 characters."));
            }
            passphrase(*words, separator, *capitals, *number)?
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

/// Draws whole passwords until one has every kind, so that all of those are equally likely.
fn password(length: usize, sets: &[Vec<char>]) -> Result<(Zeroizing<String>, f64), AppError> {
    let all: Vec<char> = sets.concat();
    let mut text = Zeroizing::new(String::with_capacity(length));
    loop {
        for _ in 0..length {
            text.push(all[random_below(all.len())?]);
        }
        if sets.iter().all(|set| text.contains(set.as_slice())) {
            return Ok((text, accepted_bits(length, sets, all.len())));
        }
        text.zeroize();
    }
}

/// The logarithm of how many passwords have every kind, by inclusion and exclusion.
fn accepted_bits(length: usize, sets: &[Vec<char>], all: usize) -> f64 {
    let share: f64 = (0..1usize << sets.len())
        .map(|missing| {
            let left_out = |i: &usize| missing >> i & 1 == 1;
            let gone: usize = (0..sets.len()).filter(left_out).map(|i| sets[i].len()).sum();
            let sign = if missing.count_ones() % 2 == 0 { 1.0 } else { -1.0 };
            sign * ((all - gone) as f64 / all as f64).powi(length as i32)
        })
        .sum();
    length as f64 * (all as f64).log2() + share.log2()
}

fn passphrase(
    count: usize,
    separator: &str,
    capitals: bool,
    number: bool,
) -> Result<(Zeroizing<String>, f64), AppError> {
    let words: Vec<&str> = WORDS.lines().collect();
    // The longest word has 9 letters, so the text never has to move to a larger buffer.
    let mut text = Zeroizing::new(String::with_capacity(count * (9 + separator.len()) + 2));
    let mut bits = count as f64 * (words.len() as f64).log2();
    let numbered = if number { random_below(count)? } else { count };
    for i in 0..count {
        if i > 0 {
            text.push_str(separator);
        }
        let word = words[random_below(words.len())?];
        let mut letters = word.chars();
        if capitals {
            text.extend(letters.next().map(|c| c.to_ascii_uppercase()));
        }
        text.extend(letters);
        if i == numbered {
            text.push(char::from(b'0' + random_below(10)? as u8));
            bits += 10f64.log2() + (count as f64).log2();
        }
    }
    Ok((text, bits))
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

    fn all(length: usize, avoid_lookalikes: bool) -> GeneratorOptions {
        GeneratorOptions::Password {
            length,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
            avoid_lookalikes,
        }
    }

    #[test]
    fn passwords_have_every_chosen_kind() {
        for _ in 0..500 {
            let made = generate(&all(8, true)).unwrap();
            assert_eq!(made.text.len(), 8);
            for set in [LOWER, UPPER, DIGITS, SYMBOLS] {
                assert!(made.text.contains(|c| set.contains(c)));
            }
            assert!(!made.text.contains(|c| LOOKALIKES.contains(c)));
        }
    }

    #[test]
    fn bits_count_the_possible_results() {
        // Two letters or digits with at least one of each: 36² - 26² - 10² = 520.
        let sets = [LOWER.chars().collect(), DIGITS.chars().collect()];
        assert!((accepted_bits(2, &sets, 36) - 520f64.log2()).abs() < 1e-9);
        assert_eq!(generate(&all(20, false)).unwrap().strength, Strength::VeryStrong);
        let words = GeneratorOptions::Passphrase {
            words: 5,
            separator: "-".into(),
            capitals: false,
            number: false,
        };
        assert_eq!(generate(&words).unwrap().bits, 64);
    }

    #[test]
    fn passphrases_use_the_list() {
        assert_eq!(WORDS.lines().count(), 7776);
        assert_eq!(WORDS.lines().map(str::len).max(), Some(9));
        let options = GeneratorOptions::Passphrase {
            words: 6,
            separator: " ".into(),
            capitals: true,
            number: true,
        };
        let text = generate(&options).unwrap().text;
        assert_eq!(text.split(' ').count(), 6);
        assert_eq!(text.chars().filter(char::is_ascii_digit).count(), 1);
        for word in text.split(' ') {
            assert!(word.starts_with(|c: char| c.is_ascii_uppercase()));
            let word = word.trim_end_matches(|c: char| c.is_ascii_digit()).to_lowercase();
            // Four words have a hyphen, such as "t-shirt".
            assert!(WORDS.lines().any(|w| w == word));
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
        let none = GeneratorOptions::Password {
            length: 20,
            lower: false,
            upper: false,
            digits: false,
            symbols: false,
            avoid_lookalikes: false,
        };
        assert!(generate(&none).is_err());
        assert!(generate(&all(7, false)).is_err());
        assert!(generate(&all(129, false)).is_err());
    }

    #[test]
    fn strength_is_an_estimate() {
        assert!(strength("password1234") <= Strength::Weak);
        assert!(strength("violet heron rides 42 trams") >= Strength::Strong);
        assert!(strength(&"é".repeat(5000)) <= Strength::VeryStrong);
    }
}
