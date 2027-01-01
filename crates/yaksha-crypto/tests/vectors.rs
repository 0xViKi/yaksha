//! Reference values. The Yaksha ones were calculated separately in Python.

use std::time::{Duration, Instant};

use serde_json::Value;
use yaksha_crypto::{
    CryptoError, KdfParams, Key32, Purpose, Sealed, check_value, derive, manifest_mac, open,
    password_secret, same, seal, seal_with_nonce, unwrap, wrap,
};

const VAULT_ID: [u8; 16] = [0x11; 16];
const FAST: KdfParams = KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 };

fn test_key() -> Key32 {
    Key32::from_test_bytes(std::array::from_fn(|i| i as u8))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
}

#[test]
fn hkdf_matches_reference() {
    let key = test_key();
    let derived = |p| hex(derive(&key, &VAULT_ID, p).expose_for_test());
    let check = |p| hex(&check_value(&key, &VAULT_ID, p));
    assert_eq!(
        derived(Purpose::PasswordWrap),
        "3dc783cee9f4daeea845e3e8add1014073f34511dc4d4acae010199fbe69203a"
    );
    assert_eq!(
        check(Purpose::PasswordCheck),
        "e898a7929681eb3e7140086a71e89f72c9a3963f8b4ab4ca3e01b147bdddcaaf"
    );
    assert_eq!(
        derived(Purpose::RecoveryWrap),
        "8bb58e9123bcc261bc313037558fa7cf523dd7436114f152da63a646aafc3984"
    );
    assert_eq!(
        check(Purpose::RecoveryCheck),
        "7a307df1f7eec823cdeaa00bb718c8524659049c8812b218dc57eec8d8f334cb"
    );
    assert_eq!(
        derived(Purpose::ItemWrap),
        "d2adcf4e267c3f9319a299ce5fd44f1aa3001ecd13795de126e11057f8c2869e"
    );
    assert_eq!(
        derived(Purpose::Manifest),
        "f02890f87eff955e36abf8b0b83f69c8e461f0426dabf7ab673985f529fe9cfa"
    );
}

#[test]
#[should_panic(expected = "check purposes only")]
fn check_value_never_returns_a_working_key() {
    check_value(&test_key(), &VAULT_ID, Purpose::ItemWrap);
}

#[test]
fn password_hash_matches_reference() {
    let secret = password_secret("correct horse battery", &[0x22; 16], &FAST).unwrap();
    assert_eq!(
        hex(secret.expose_for_test()),
        "be772e1345e9f688eb5019d75146b25022d6f4c8bc8d09cc4f64ceac460d65f7"
    );
}

#[test]
fn argon2_matches_rfc9106() {
    use argon2::{Algorithm, Argon2, AssociatedData, ParamsBuilder, Version};
    let params = ParamsBuilder::new()
        .m_cost(32)
        .t_cost(3)
        .p_cost(4)
        .data(AssociatedData::new(&[4; 12]).unwrap())
        .build()
        .unwrap();
    let hasher =
        Argon2::new_with_secret(&[3; 8], Algorithm::Argon2id, Version::V0x13, params).unwrap();
    let mut out = [0; 32];
    hasher.hash_password_into(&[1; 32], &[2; 16], &mut out).unwrap();
    assert_eq!(hex(&out), "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659");
}

#[test]
fn unicode_forms_unlock_alike() {
    let composed = password_secret("caf\u{e9} au lait!", &[0x22; 16], &FAST).unwrap();
    let decomposed = password_secret("cafe\u{301} au lait!", &[0x22; 16], &FAST).unwrap();
    assert!(same(composed.expose_for_test(), decomposed.expose_for_test()));
}

#[test]
fn trailing_space_matters() {
    let plain = password_secret("correct horse battery", &[0x22; 16], &FAST).unwrap();
    let spaced = password_secret("correct horse battery ", &[0x22; 16], &FAST).unwrap();
    assert!(!same(plain.expose_for_test(), spaced.expose_for_test()));
}

#[test]
fn kdf_limits_refused() {
    let ok = FAST;
    let bad = [
        KdfParams { memory_kib: 65_535, ..ok },
        KdfParams { memory_kib: 1_048_577, ..ok },
        KdfParams { passes: 2, ..ok },
        KdfParams { passes: 17, ..ok },
        KdfParams { lanes: 3, ..ok },
        KdfParams { lanes: 9, ..ok },
        KdfParams { memory_kib: u32::MAX, passes: u32::MAX, lanes: u32::MAX },
    ];
    for params in bad {
        let started = Instant::now();
        let result = password_secret("correct horse battery", &[0x22; 16], &params);
        assert!(matches!(result, Err(CryptoError::KdfLimits)), "{params:?}");
        assert!(started.elapsed() < Duration::from_millis(50), "{params:?}");
    }
}

#[test]
fn wrong_key_aad_nonce_or_byte_fails() {
    let key = test_key();
    let sealed = seal(&key, b"place", b"hello").unwrap();
    assert_eq!(*open(&key, b"place", &sealed).unwrap(), b"hello");

    let refused = |key: &Key32, aad: &[u8], sealed: &Sealed| {
        assert!(matches!(open(key, aad, sealed), Err(CryptoError::Authentication)));
    };
    refused(&Key32::generate().unwrap(), b"place", &sealed);
    refused(&key, b"other", &sealed);
    let mut nonce = sealed.nonce;
    nonce[0] ^= 1;
    refused(&key, b"place", &Sealed { nonce, ciphertext: sealed.ciphertext.clone() });
    for i in 0..sealed.ciphertext.len() {
        let mut ciphertext = sealed.ciphertext.clone();
        ciphertext[i] ^= 1;
        refused(&key, b"place", &Sealed { nonce: sealed.nonce, ciphertext });
    }
    refused(&key, b"place", &Sealed { nonce: sealed.nonce, ciphertext: vec![] });
}

#[test]
fn wrapped_key_round_trips() {
    let (outer, inner) = (test_key(), Key32::generate().unwrap());
    let sealed = wrap(&outer, b"slot", &inner).unwrap();
    assert_eq!(sealed.ciphertext.len(), 48);
    let back = unwrap(&outer, b"slot", &sealed).unwrap();
    assert!(same(back.expose_for_test(), inner.expose_for_test()));
    assert!(matches!(unwrap(&outer, b"tols", &sealed), Err(CryptoError::Authentication)));
    // Correctly sealed, but not a 32-byte key.
    let short = seal(&outer, b"slot", &[0; 31]).unwrap();
    assert!(matches!(unwrap(&outer, b"slot", &short), Err(CryptoError::Authentication)));
}

fn cases(file: &str) -> Vec<(Value, Value)> {
    let file: Value = serde_json::from_str(file).unwrap();
    let mut all = Vec::new();
    for group in file["testGroups"].as_array().unwrap() {
        for test in group["tests"].as_array().unwrap() {
            all.push((group.clone(), test.clone()));
        }
    }
    assert_eq!(all.len() as u64, file["numberOfTests"].as_u64().unwrap());
    all
}

fn bytes(test: &Value, field: &str) -> Vec<u8> {
    unhex(test[field].as_str().unwrap())
}

#[test]
fn wycheproof_xchacha20_poly1305() {
    let mut ran = 0;
    for (_, test) in cases(include_str!("vectors/xchacha20_poly1305_test.json")) {
        let id = &test["tcId"];
        let valid = test["result"] == "valid";
        let Ok(nonce) = <[u8; 24]>::try_from(bytes(&test, "iv")) else {
            assert!(!valid, "case {id}: only invalid cases have another nonce length");
            continue;
        };
        ran += 1;
        let key = Key32::from_test_bytes(bytes(&test, "key").try_into().unwrap());
        let (aad, msg) = (bytes(&test, "aad"), bytes(&test, "msg"));
        let mut ciphertext = bytes(&test, "ct");
        ciphertext.extend(bytes(&test, "tag"));
        let sealed = Sealed { nonce, ciphertext };
        match open(&key, &aad, &sealed) {
            Ok(plain) => assert!(valid && *plain == msg, "case {id}"),
            Err(_) => assert!(!valid, "case {id}"),
        }
        if valid {
            let again = seal_with_nonce(&key, nonce, &aad, &msg).unwrap();
            assert_eq!(again.ciphertext, sealed.ciphertext, "case {id}");
        }
    }
    assert!(ran > 200, "only {ran} cases ran");
}

// Yaksha only uses 32-byte keys, so the HKDF and HMAC files run against the same crates directly.
#[test]
fn wycheproof_hkdf_sha256() {
    for (_, test) in cases(include_str!("vectors/hkdf_sha256_test.json")) {
        let id = &test["tcId"];
        let mut out = vec![0; test["size"].as_u64().unwrap() as usize];
        let result =
            hkdf::Hkdf::<sha2::Sha256>::new(Some(&bytes(&test, "salt")), &bytes(&test, "ikm"))
                .expand(&bytes(&test, "info"), &mut out);
        if test["result"] == "valid" {
            assert!(result.is_ok() && out == bytes(&test, "okm"), "case {id}");
        } else {
            assert!(result.is_err() || out != bytes(&test, "okm"), "case {id}");
        }
    }
}

#[test]
fn wycheproof_hmac_sha256() {
    use hmac::{KeyInit, Mac};
    let mut through_yaksha = 0;
    for (group, test) in cases(include_str!("vectors/hmac_sha256_test.json")) {
        let id = &test["tcId"];
        let valid = test["result"] == "valid";
        let (key, msg, tag) = (bytes(&test, "key"), bytes(&test, "msg"), bytes(&test, "tag"));
        let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(&key).unwrap();
        mac.update(&msg);
        let full = mac.finalize().into_bytes();
        let size = group["tagSize"].as_u64().unwrap() as usize / 8;
        assert_eq!(full[..size] == tag[..], valid, "case {id}");
        if let (Ok(key), Ok(tag)) = (<[u8; 32]>::try_from(key), <[u8; 32]>::try_from(tag)) {
            through_yaksha += 1;
            assert_eq!(
                same(&manifest_mac(&Key32::from_test_bytes(key), &msg), &tag),
                valid,
                "case {id}"
            );
        }
    }
    assert!(through_yaksha > 20, "only {through_yaksha} cases ran through manifest_mac");
}

#[test]
fn calibrated_settings_are_allowed() {
    let params = yaksha_crypto::calibrate();
    assert_eq!((params.memory_kib, params.lanes), (262_144, 4));
    assert!((3..=16).contains(&params.passes));
    password_secret("correct horse battery", &[0x22; 16], &params).unwrap();
}
