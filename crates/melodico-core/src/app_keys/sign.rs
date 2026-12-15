//! Signed addresses for the apps: an app opens the stream of a radio station as it is,
//! without signing in, so the address carries `sig`, an HMAC-SHA256 under a key derived from the key
//! of the app. Revoking the key, disabling its user or taking `app_access` away stops every address
//! signed with it. See docs/subsonic.md, "Internet radio".

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use super::aad;
use super::verify::{Candidate, Refused, rights};
use crate::access::Access;
use crate::crypto::MasterKey;
use crate::db::Db;

/// What the key of an app is derived for: signed addresses, nothing else.
const PURPOSE: &[u8] = b"melodico signed address v1";

/// Signs and checks addresses with the key of an app. No `Debug`: it holds a secret.
pub struct Signer {
    pub user_id: i64,
    pub key_id: i64,
    /// What the user may do and see now.
    pub access: Access,
    key: Zeroizing<Vec<u8>>,
}

impl Signer {
    /// The signature of `what`, in hex.
    pub fn sign(&self, what: &str) -> String {
        hex::encode(self.mac(what).finalize().into_bytes())
    }

    /// `signature` is that of `what`; compared in a time that does not depend on its bytes.
    pub fn check(&self, what: &str, signature: &str) -> bool {
        hex::decode(signature).is_ok_and(|given| self.mac(what).verify_slice(&given).is_ok())
    }

    fn mac(&self, what: &str) -> Hmac<Sha256> {
        let mut mac =
            <Hmac<Sha256> as KeyInit>::new_from_slice(&self.key).expect("HMAC takes any key");
        mac.update(what.as_bytes());
        mac
    }
}

/// The signer of the key `key_id`, or why it signs nothing: revoked, unknown, of a disabled user or
/// of another master key (`Wrong`), or of a user without `app_access` (`Forbidden`).
pub async fn signer(
    db: &Db,
    master: &MasterKey,
    key_id: i64,
) -> sqlx::Result<Result<Signer, Refused>> {
    let Some(key) = by_id(db, key_id).await? else {
        return Ok(Err(Refused::Wrong));
    };
    let Ok(secret) = master.decrypt(&key.key_ciphertext, &aad(key.id)) else {
        return Ok(Err(Refused::Wrong));
    };
    let access = match rights(&key)? {
        Ok(access) => access,
        Err(refused) => return Ok(Err(refused)),
    };
    let mut derive =
        <Hmac<Sha256> as KeyInit>::new_from_slice(&secret).expect("HMAC takes any key");
    derive.update(PURPOSE);
    Ok(Ok(Signer {
        user_id: key.user_id,
        key_id: key.id,
        access,
        key: Zeroizing::new(derive.finalize().into_bytes().to_vec()),
    }))
}

/// The key `id`, if it is not revoked and its user is not disabled.
async fn by_id(db: &Db, id: i64) -> sqlx::Result<Option<Candidate>> {
    sqlx::query_as!(
        Candidate,
        r#"SELECT k.id, k.user_id, k.key_ciphertext, k.last_used_at, u.role, u.perm_overrides,
                  u.lib_music AS "lib_music: bool", u.lib_audiobooks AS "lib_audiobooks: bool",
                  u.lib_radio AS "lib_radio: bool", u.max_quality
           FROM app_keys k JOIN users u ON u.id = k.user_id
           WHERE k.id = ? AND k.revoked_at IS NULL AND u.disabled = 0"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

#[cfg(test)]
mod tests;
