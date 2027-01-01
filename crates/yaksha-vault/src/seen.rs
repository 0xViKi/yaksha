/// The highest generation this device has seen of each vault, kept outside the vault file.
///
/// It lets the app warn when a file was replaced by an older copy. The record is advisory,
/// because someone who can replace the file may also be able to change it.
pub trait SeenGenerations {
    fn highest(&self, vault_id: &[u8; 16]) -> Option<u64>;
    fn record(&self, vault_id: &[u8; 16], generation: u64);
}
