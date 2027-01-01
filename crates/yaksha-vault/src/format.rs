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

/// A short text after its length in one byte.
pub fn label(text: &str) -> Vec<u8> {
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

/// Receives an encoded row: integers at their own width, byte fields after their length as u32.
trait RowOut {
    fn put(&mut self, bytes: &[u8]);

    fn field(&mut self, bytes: &[u8]) {
        let length = u32::try_from(bytes.len()).expect("stored fields are far below 4 GiB");
        self.put(&length.to_le_bytes());
        self.put(bytes);
    }
}

impl RowOut for Sha256 {
    fn put(&mut self, bytes: &[u8]) {
        self.update(bytes);
    }
}

impl RowOut for Vec<u8> {
    fn put(&mut self, bytes: &[u8]) {
        self.extend_from_slice(bytes);
    }
}

fn write_slot(slot: &SlotRow, out: &mut impl RowOut) {
    out.put(&[slot.slot_type as u8]);
    for setting in [slot.kdf.memory_kib, slot.kdf.passes, slot.kdf.lanes] {
        out.put(&setting.to_le_bytes());
    }
    for field in [&slot.salt[..], &slot.check_value, &slot.wrapped.nonce, &slot.wrapped.ciphertext]
    {
        out.field(field);
    }
}

fn write_record(row: &RecordRow, out: &mut impl RowOut) {
    out.field(&row.id.item_id);
    out.put(&row.id.revision.to_le_bytes());
    out.put(&[row.id.kind as u8, row.id.state as u8]);
    match &row.body {
        Some(body) => {
            for sealed in [&body.key, &body.summary, &body.secret] {
                out.field(&sealed.nonce);
                out.field(&sealed.ciphertext);
            }
        }
        None => (0..6).for_each(|_| out.field(&[])),
    }
}

/// The bytes that `slot_digest` hashes.
pub fn encode_slot(slot: &SlotRow) -> Vec<u8> {
    let mut out = Vec::new();
    write_slot(slot, &mut out);
    out
}

/// The bytes that `digest` hashes.
pub fn encode_record(row: &RecordRow) -> Vec<u8> {
    let mut out = Vec::new();
    write_record(row, &mut out);
    out
}

/// Reads what `RowOut` wrote. Everything that could not have been written is `None`.
struct RowIn<'a>(&'a [u8]);

impl<'a> RowIn<'a> {
    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*head)
    }

    fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    fn field(&mut self) -> Option<&'a [u8]> {
        let length = self.u32()? as usize;
        let (field, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(field)
    }

    fn fixed<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.field()?.try_into().ok()
    }

    fn sealed(&mut self, valid: impl Fn(usize) -> bool) -> Option<Sealed> {
        let nonce = self.fixed()?;
        let ciphertext = self.field().filter(|c| valid(c.len()))?.to_vec();
        Some(Sealed { nonce, ciphertext })
    }

    fn end(&self) -> Option<()> {
        self.0.is_empty().then_some(())
    }
}

pub fn decode_slot(bytes: &[u8]) -> Option<SlotRow> {
    let mut row = RowIn(bytes);
    let slot_type = match row.array()? {
        [1] => SlotType::Password,
        [2] => SlotType::Recovery,
        _ => return None,
    };
    let kdf = KdfParams { memory_kib: row.u32()?, passes: row.u32()?, lanes: row.u32()? };
    let (salt, check_value) = (row.fixed()?, row.fixed()?);
    let wrapped = row.sealed(|length| length == 48)?;
    row.end()?;
    let none = KdfParams { memory_kib: 0, passes: 0, lanes: 0 };
    let valid = slot_type == SlotType::Password || (kdf == none && salt == [0; 16]);
    valid.then_some(SlotRow { slot_type, kdf, salt, check_value, wrapped })
}

pub fn decode_record(bytes: &[u8]) -> Option<RecordRow> {
    let mut row = RowIn(bytes);
    let item_id = row.fixed()?;
    let revision = row.array().map(u64::from_le_bytes)?;
    let [kind, state] = row.array()?;
    let kind = match kind {
        1 => Kind::Item,
        2 => Kind::Organiser,
        _ => return None,
    };
    let state = match state {
        0 => State::Live,
        1 => State::Trash,
        2 => State::Deleted,
        _ => return None,
    };
    let body = if state == State::Deleted {
        (0..6).try_for_each(|_| row.field().filter(|f| f.is_empty()).map(drop))?;
        None
    } else {
        let content = |l: usize| (272..=MAX_CIPHERTEXT).contains(&l) && l % BLOCK == 16;
        Some(RecordBody {
            key: row.sealed(|length| length == 48)?,
            summary: row.sealed(content)?,
            secret: row.sealed(content)?,
        })
    };
    row.end()?;
    let valid = (1..=i64::MAX as u64).contains(&revision);
    valid.then_some(RecordRow { id: RecordId { item_id, revision, kind, state }, body })
}

pub fn slot_digest(slot: &SlotRow) -> [u8; 32] {
    let mut hasher = Sha256::new();
    write_slot(slot, &mut hasher);
    hasher.finalize().into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordDigest {
    pub item_id: [u8; 16],
    pub revision: u64,
    pub sha256: [u8; 32],
}

pub fn digest(row: &RecordRow) -> RecordDigest {
    let mut hasher = Sha256::new();
    write_record(row, &mut hasher);
    let sha256 = hasher.finalize().into();
    RecordDigest { item_id: row.id.item_id, revision: row.id.revision, sha256 }
}

/// Authenticates both slots and every revision. `records` may be in any order.
pub fn manifest_tag(
    key: &Key32,
    vault_id: &[u8; 16],
    generation: u64,
    slots: &[SlotRow; 2],
    records: &[RecordDigest],
) -> [u8; 32] {
    let slots = slots.each_ref().map(|slot| (slot.slot_type as u8, slot_digest(slot)));
    manifest_mac(key, &manifest_message(vault_id, generation, slots, records))
}

/// What the manifest covers. Each slot is its type and digest.
pub fn manifest_message(
    vault_id: &[u8; 16],
    generation: u64,
    mut slots: [(u8, [u8; 32]); 2],
    records: &[RecordDigest],
) -> Vec<u8> {
    slots.sort_by_key(|(slot_type, _)| *slot_type);
    let mut records: Vec<&RecordDigest> = records.iter().collect();
    records.sort_by_key(|r| (r.item_id, r.revision));

    let mut message = label("ykv1/manifest");
    message.reserve(99 + records.len() * 56);
    message.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    message.extend_from_slice(vault_id);
    message.extend_from_slice(&generation.to_le_bytes());
    message.push(slots.len() as u8);
    for (_, digest) in slots {
        message.extend_from_slice(&digest);
    }
    message.extend_from_slice(&(records.len() as u64).to_le_bytes());
    for record in records {
        message.extend_from_slice(&record.item_id);
        message.extend_from_slice(&record.revision.to_le_bytes());
        message.extend_from_slice(&record.sha256);
    }
    message
}
