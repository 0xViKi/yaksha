use proptest::prelude::*;
use yaksha_crypto::{KdfParams, Key32, Purpose, Sealed, derive};
use yaksha_vault::format::*;

const VAULT_ID: [u8; 16] = [0x11; 16];
const ITEM_ID: [u8; 16] = [0x33; 16];
const MIB: usize = 1024 * 1024;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn kdf() -> KdfParams {
    KdfParams { memory_kib: 65_536, passes: 3, lanes: 4 }
}

fn slots() -> [SlotRow; 2] {
    [
        SlotRow {
            slot_type: SlotType::Password,
            kdf: kdf(),
            salt: [0x22; 16],
            check_value: [0x44; 32],
            wrapped: Sealed { nonce: [0x55; 24], ciphertext: vec![0x66; 48] },
        },
        SlotRow {
            slot_type: SlotType::Recovery,
            kdf: KdfParams { memory_kib: 0, passes: 0, lanes: 0 },
            salt: [0; 16],
            check_value: [0x77; 32],
            wrapped: Sealed { nonce: [0x88; 24], ciphertext: vec![0x99; 48] },
        },
    ]
}

fn manifest_key() -> Key32 {
    let vault_key = Key32::from_test_bytes(std::array::from_fn(|i| i as u8));
    derive(&vault_key, &VAULT_ID, Purpose::Manifest)
}

fn deleted(item_id: [u8; 16], revision: u64) -> RecordRow {
    RecordRow {
        id: RecordId { item_id, revision, kind: Kind::Item, state: State::Deleted },
        body: None,
    }
}

#[test]
fn slot_aad_matches_reference() {
    assert_eq!(
        hex(&slot_aad(&VAULT_ID, SlotType::Password, &kdf(), &[0x22; 16])),
        "09796b76312f736c6f740100111111111111111111111111111111110100000100030000000400000022222222222222222222222222222222"
    );
}

#[test]
fn summary_aad_matches_reference() {
    let id = RecordId { item_id: ITEM_ID, revision: 7, kind: Kind::Item, state: State::Live };
    assert_eq!(
        hex(&record_aad(Part::Summary, &VAULT_ID, &id)),
        "0c796b76312f73756d6d6172790100111111111111111111111111111111113333333333333333333333333333333307000000000000000100"
    );
    assert!(record_aad(Part::RecordKey, &VAULT_ID, &id).starts_with(b"\x0fykv1/record-key"));
    assert!(record_aad(Part::Secret, &VAULT_ID, &id).starts_with(b"\x0bykv1/secret"));
}

#[test]
fn manifest_matches_reference() {
    let tag =
        manifest_tag(&manifest_key(), &VAULT_ID, 5, &slots(), &[digest(&deleted(ITEM_ID, 8))]);
    assert_eq!(hex(&tag), "7e67548ba68997d62e111bc35fa7d77eed254b25553ddbaf7068c1ca4ae73149");
}

#[test]
fn record_order_does_not_matter() {
    // 256 sorts after 2 as a number, but before it as little-endian bytes.
    let rows = [([0x33; 16], 2), ([0x33; 16], 256), ([0x01; 16], 9), ([0xff; 16], 1)];
    let mut digests = rows.map(|(id, revision)| digest(&deleted(id, revision)));
    let tag = |d: &[RecordDigest]| manifest_tag(&manifest_key(), &VAULT_ID, 5, &slots(), d);
    let sorted = tag(&digests);
    digests.reverse();
    assert_eq!(tag(&digests), sorted);
    digests.swap(0, 2);
    assert_eq!(tag(&digests), sorted);
    assert_ne!(tag(&digests[1..]), sorted);
}

#[test]
fn every_row_field_changes_the_digest() {
    let sealed = |byte| Sealed { nonce: [byte; 24], ciphertext: vec![byte; 48] };
    let row = || RecordRow {
        id: RecordId { item_id: ITEM_ID, revision: 7, kind: Kind::Item, state: State::Live },
        body: Some(RecordBody { key: sealed(1), summary: sealed(2), secret: sealed(3) }),
    };
    let base = digest(&row()).sha256;
    let changes: [fn(&mut RecordRow); 10] = [
        |r| r.id.item_id[0] ^= 1,
        |r| r.id.revision += 1,
        |r| r.id.kind = Kind::Organiser,
        |r| r.id.state = State::Trash,
        |r| r.body.as_mut().unwrap().key.nonce[0] ^= 1,
        |r| r.body.as_mut().unwrap().key.ciphertext[0] ^= 1,
        |r| r.body.as_mut().unwrap().summary.nonce[0] ^= 1,
        |r| r.body.as_mut().unwrap().summary.ciphertext[0] ^= 1,
        |r| r.body.as_mut().unwrap().secret.nonce[0] ^= 1,
        |r| r.body.as_mut().unwrap().secret.ciphertext[0] ^= 1,
    ];
    for (i, change) in changes.iter().enumerate() {
        let mut changed = row();
        change(&mut changed);
        assert_ne!(digest(&changed).sha256, base, "change {i}");
    }
}

#[test]
fn padding() {
    for (length, padded) in [(0, 256), (252, 256), (253, 512), (MIB, MIB + 256)] {
        let json = vec![b'x'; length];
        let out = pad(&json).unwrap();
        assert_eq!(out.len(), padded);
        assert_eq!(unpad(&out).unwrap(), json);
    }
    assert!(matches!(pad(&vec![b'x'; MIB + 1]), Err(FormatError::TooLarge)));

    let good = pad(b"{}").unwrap().to_vec();
    let refused = |bytes: &[u8]| assert!(matches!(unpad(bytes), Err(FormatError::Padding)));
    let mut non_zero = good.clone();
    *non_zero.last_mut().unwrap() = 1;
    refused(&non_zero);
    let mut past_end = good.clone();
    past_end[..4].copy_from_slice(&253u32.to_le_bytes());
    refused(&past_end);
    past_end[..4].copy_from_slice(&u32::MAX.to_le_bytes());
    refused(&past_end);
    let mut extra_block = good.clone();
    extra_block.extend([0; 256]);
    refused(&extra_block);
    refused(&good[..255]);
    refused(&[]);
    // Consistent, but longer than the limit.
    let mut long = vec![0; MIB + 256];
    long[..4].copy_from_slice(&(MIB as u32 + 1).to_le_bytes());
    refused(&long);
}

proptest! {
    #[test]
    fn pad_round_trip(json in prop::collection::vec(any::<u8>(), 0..4096)) {
        let padded = pad(&json).unwrap();
        prop_assert_eq!(padded.len() % 256, 0);
        prop_assert_eq!(unpad(&padded).unwrap(), &json[..]);
    }
}
