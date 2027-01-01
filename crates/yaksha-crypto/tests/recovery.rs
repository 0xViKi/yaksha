use yaksha_crypto::{CryptoError, Key32, RecoveryKey, same};

const SHOWN: &str = "000G-40R4-0M30-E209-185G-R38E-1W81-24GK-2GAH-C5RR-34D1-P70X-3RFR-5753";

fn reference() -> Key32 {
    Key32::from_test_bytes(std::array::from_fn(|i| i as u8))
}

fn parses_to_reference(text: &str) -> bool {
    let key = RecoveryKey::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    same(key.as_key().expose_for_test(), reference().expose_for_test())
}

#[test]
fn display_matches_reference() {
    assert_eq!(*RecoveryKey::from_test_key(reference()).to_display(), SHOWN);
}

#[test]
fn forgiving_input() {
    assert!(parses_to_reference(SHOWN));
    assert!(parses_to_reference(&SHOWN.to_lowercase()));
    assert!(parses_to_reference(&SHOWN.replace('-', "")));
    assert!(parses_to_reference(&format!("  {}\n", SHOWN.replace('-', " "))));
    assert!(parses_to_reference(&SHOWN.replace('0', "O")));
    assert!(parses_to_reference(&SHOWN.replace('0', "o")));
    for one in ["I", "i", "L", "l"] {
        assert!(parses_to_reference(&SHOWN.replace('1', one)));
    }
}

#[test]
fn typing_mistake_reported() {
    for (i, old) in SHOWN.char_indices().filter(|(_, c)| *c != '-') {
        for new in "0123456789ABCDEFGHJKMNPQRSTVWXYZ".chars().filter(|c| *c != old) {
            let mut typed = SHOWN.to_string();
            typed.replace_range(i..=i, &new.to_string());
            assert!(
                matches!(RecoveryKey::parse(&typed), Err(CryptoError::RecoveryChecksum)),
                "{typed}"
            );
        }
    }
}

#[test]
fn wrong_length_or_symbol_reported() {
    for text in ["", "000G", &SHOWN[1..], &format!("{SHOWN}0"), &SHOWN.replace('G', "U"), "é"] {
        assert!(matches!(RecoveryKey::parse(text), Err(CryptoError::RecoveryChecksum)), "{text}");
    }
}

#[test]
fn generated_keys_round_trip() {
    let key = RecoveryKey::generate().unwrap();
    let back = RecoveryKey::parse(&key.to_display()).unwrap();
    assert!(same(key.as_key().expose_for_test(), back.as_key().expose_for_test()));
}
