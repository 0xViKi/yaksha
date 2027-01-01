//! Byte layouts of format version 1: padding, associated data and the manifest.

use sha2::{Digest, Sha256};
use yaksha_crypto::{KdfParams, Key32, Sealed, manifest_mac};
use zeroize::Zeroizing;

pub const FORMAT_VERSION: u16 = 1;
/// The largest JSON object, before padding.
pub const MAX_JSON: usize = 1024 * 1024;
const BLOCK: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FormatError {
    #[error("the content is larger than 1 MiB")]
    TooLarge,
    #[error("the content is not padded correctly")]
    Padding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotType {
    Password = 1,
    Recovery = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Item = 1,
    Organiser = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Live = 0,
    Trash = 1,
    Deleted = 2,
}

/// One wrapped copy of the vault key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRow {
    pub slot_type: SlotType,
    pub kdf: KdfParams,
    pub salt: [u8; 16],
    pub check_value: [u8; 32],
    pub wrapped: Sealed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordId {
    pub item_id: [u8; 16],
    pub revision: u64,
    pub kind: Kind,
    pub state: State,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordBody {
    pub key: Sealed,
    pub summary: Sealed,
    pub secret: Sealed,
}

/// One revision of an item. `body` is `None` when the item is permanently deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRow {
    pub id: RecordId,
    pub body: Option<RecordBody>,
}

/// Length, JSON, then zeros up to the next multiple of 256.
pub fn pad(json: &[u8]) -> Result<Zeroizing<Vec<u8>>, FormatError> {
    if json.len() > MAX_JSON {
        return Err(FormatError::TooLarge);
    }
    let size = padded_size(json.len());
    let mut out = Zeroizing::new(Vec::with_capacity(size));
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(json);
    out.resize(size, 0);
    Ok(out)
}

pub fn unpad(padded: &[u8]) -> Result<&[u8], FormatError> {
    let (length, rest) = padded.split_first_chunk::<4>().ok_or(FormatError::Padding)?;
    let length = u32::from_le_bytes(*length) as usize;
    if length > MAX_JSON || padded.len() != padded_size(length) {
        return Err(FormatError::Padding);
    }
    let (json, zeros) = rest.split_at(length);
    if zeros.iter().any(|b| *b != 0) {
        return Err(FormatError::Padding);
    }
    Ok(json)
}

const fn padded_size(json_length: usize) -> usize {
    (4 + json_length).next_multiple_of(BLOCK)
}

/// The largest stored summary or secret: the largest padded JSON and a 16-byte tag.
pub(crate) const MAX_CIPHERTEXT: usize = padded_size(MAX_JSON) + 16;

fn label(text: &str) -> Vec<u8> {
    let length = u8::try_from(text.len()).expect("labels are short");
    let mut out = vec![length];
    out.extend_from_slice(text.as_bytes());
    out
}

pub fn slot_aad(
    vault_id: &[u8; 16],
    slot_type: SlotType,
    kdf: &KdfParams,
    salt: &[u8; 16],
) -> Vec<u8> {
    let mut out = label("ykv1/slot");
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(vault_id);
    out.push(slot_type as u8);
    for setting in [kdf.memory_kib, kdf.passes, kdf.lanes] {
        out.extend_from_slice(&setting.to_le_bytes());
    }
    out.extend_from_slice(salt);
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    RecordKey,
    Summary,
    Secret,
}

pub fn record_aad(part: Part, vault_id: &[u8; 16], id: &RecordId) -> Vec<u8> {
    let mut out = label(match part {
        Part::RecordKey => "ykv1/record-key",
        Part::Summary => "ykv1/summary",
        Part::Secret => "ykv1/secret",
    });
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(vault_id);
    out.extend_from_slice(&id.item_id);
    out.extend_from_slice(&id.revision.to_le_bytes());
    out.push(id.kind as u8);
    out.push(id.state as u8);
    out
}

/// Hashes an encoded row: integers at their own width, byte fields after their length as u32.
struct RowHasher(Sha256);

impl RowHasher {
    fn new() -> Self {
        Self(Sha256::new())
    }

    fn integer(mut self, little_endian: &[u8]) -> Self {
        self.0.update(little_endian);
        self
    }

    fn bytes(mut self, field: &[u8]) -> Self {
        let length = u32::try_from(field.len()).expect("stored fields are far below 4 GiB");
        self.0.update(length.to_le_bytes());
        self.0.update(field);
        self
    }

    fn finish(self) -> [u8; 32] {
        self.0.finalize().into()
    }
}

fn slot_digest(slot: &SlotRow) -> [u8; 32] {
    RowHasher::new()
        .integer(&[slot.slot_type as u8])
        .integer(&slot.kdf.memory_kib.to_le_bytes())
        .integer(&slot.kdf.passes.to_le_bytes())
        .integer(&slot.kdf.lanes.to_le_bytes())
        .bytes(&slot.salt)
        .bytes(&slot.check_value)
        .bytes(&slot.wrapped.nonce)
        .bytes(&slot.wrapped.ciphertext)
        .finish()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordDigest {
    pub item_id: [u8; 16],
    pub revision: u64,
    pub sha256: [u8; 32],
}

pub fn digest(row: &RecordRow) -> RecordDigest {
    let mut hasher = RowHasher::new()
        .bytes(&row.id.item_id)
        .integer(&row.id.revision.to_le_bytes())
        .integer(&[row.id.kind as u8])
        .integer(&[row.id.state as u8]);
    match &row.body {
        Some(body) => {
            for sealed in [&body.key, &body.summary, &body.secret] {
                hasher = hasher.bytes(&sealed.nonce).bytes(&sealed.ciphertext);
            }
        }
        None => {
            for _ in 0..6 {
                hasher = hasher.bytes(&[]);
            }
        }
    }
    RecordDigest { item_id: row.id.item_id, revision: row.id.revision, sha256: hasher.finish() }
}

/// Authenticates both slots and every revision. `records` may be in any order.
pub fn manifest_tag(
    key: &Key32,
    vault_id: &[u8; 16],
    generation: u64,
    slots: &[SlotRow; 2],
    records: &[RecordDigest],
) -> [u8; 32] {
    let mut slots: Vec<&SlotRow> = slots.iter().collect();
    slots.sort_by_key(|s| s.slot_type as u8);
    let mut records: Vec<&RecordDigest> = records.iter().collect();
    records.sort_by_key(|r| (r.item_id, r.revision));

    let mut message = label("ykv1/manifest");
    message.reserve(99 + records.len() * 56);
    message.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    message.extend_from_slice(vault_id);
    message.extend_from_slice(&generation.to_le_bytes());
    message.push(slots.len() as u8);
    for slot in slots {
        message.extend_from_slice(&slot_digest(slot));
    }
    message.extend_from_slice(&(records.len() as u64).to_le_bytes());
    for record in records {
        message.extend_from_slice(&record.item_id);
        message.extend_from_slice(&record.revision.to_le_bytes());
        message.extend_from_slice(&record.sha256);
    }
    manifest_mac(key, &message)
}
