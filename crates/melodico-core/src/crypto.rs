//! Encryption of the secrets melodico stores (API keys, Subsonic keys): AES-256-GCM under the master
//! key. See docs/database.md.

mod key;

use std::fmt;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, Nonce, Payload};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

/// The master key. `Debug` shows only its id, so the key never reaches a log.
pub struct MasterKey {
    /// The AES key schedule. The raw key is zeroed once this is built, and this when dropped.
    cipher: Aes256Gcm,
    /// The first 8 hex digits of the SHA-256 of the key, stored with every encrypted value.
    id: String,
    /// The key of [`MasterKey::lookup`], derived from the master key.
    lookup: Zeroizing<[u8; 32]>,
}

/// Where an encrypted value is stored. The value decrypts only with the same table, column and row,
/// so it cannot be moved to another row.
pub struct Aad(String);

impl Aad {
    /// The row is its primary key, which must not change: not an implicit `rowid`.
    pub fn new(table: &str, column: &str, row: impl fmt::Display) -> Self {
        Self(format!("{table}\0{column}\0{row}"))
    }
}

/// Why a stored value does not decrypt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecryptError {
    /// Encrypted with another master key: the secret must be entered again.
    OtherKey,
    /// Not an encrypted value, or changed since it was encrypted, or stored for another row.
    Invalid,
}

impl MasterKey {
    /// The first 8 hex digits of the SHA-256 of the key.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// `plaintext` encrypted for `aad` with a random 96-bit nonce, as
    /// `v1:<key id>:<nonce base64>:<ciphertext base64>`.
    pub fn encrypt(&self, plaintext: &[u8], aad: &Aad) -> String {
        let mut nonce = [0u8; 12];
        getrandom::fill(&mut nonce).expect("random numbers from the system");
        let payload = Payload {
            msg: plaintext,
            aad: aad.0.as_bytes(),
        };
        let ciphertext = self
            .cipher
            .encrypt(&Nonce::<Aes256Gcm>::from(nonce), payload)
            .expect("AES-GCM encrypts any secret melodico stores");
        format!(
            "v1:{}:{}:{}",
            self.id,
            STANDARD.encode(nonce),
            STANDARD.encode(ciphertext)
        )
    }

    /// The HMAC-SHA256 of `value` in hex, under a key derived from the master key: finds a stored
    /// secret by its value, such as the `apiKey` of an app, without decrypting every one.
    pub fn lookup(&self, value: &[u8]) -> String {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(self.lookup.as_slice())
            .expect("HMAC takes any key");
        mac.update(value);
        hex::encode(mac.finalize().into_bytes())
    }

    /// The plaintext of a value from `encrypt` with the same `aad`.
    pub fn decrypt(&self, value: &str, aad: &Aad) -> Result<Zeroizing<Vec<u8>>, DecryptError> {
        let mut parts = value.split(':');
        let (Some("v1"), Some(id), Some(nonce), Some(ciphertext), None) = (
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
            parts.next(),
        ) else {
            return Err(DecryptError::Invalid);
        };
        if id != self.id {
            return Err(DecryptError::OtherKey);
        }
        let nonce: [u8; 12] = STANDARD
            .decode(nonce)
            .ok()
            .and_then(|n| n.try_into().ok())
            .ok_or(DecryptError::Invalid)?;
        let ciphertext = STANDARD
            .decode(ciphertext)
            .map_err(|_| DecryptError::Invalid)?;
        let payload = Payload {
            msg: &ciphertext,
            aad: aad.0.as_bytes(),
        };
        self.cipher
            .decrypt(&Nonce::<Aes256Gcm>::from(nonce), payload)
            .map(Zeroizing::new)
            .map_err(|_| DecryptError::Invalid)
    }
}

impl fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MasterKey")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
