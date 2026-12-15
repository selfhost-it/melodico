//! Keys of the Subsonic apps: each user with the permission `app_access` creates one per
//! device. Apps send it as `apiKey` or, if they are old, as a password, so it is stored encrypted
//! under the master key, with an HMAC lookup value, never hashed. See docs/auth.md, "Keys for the
//! apps".

mod sign;
mod verify;

use zeroize::Zeroizing;

pub use self::sign::{Signer, signer};
pub use self::verify::{Credentials, Refused, TOUCH_EVERY, Use, Verified, verify};
use crate::crypto::{Aad, DecryptError, MasterKey};
use crate::db::Db;

/// The length of a key: 24 letters and digits, about 143 bits, short enough to type in an app.
pub const KEY_LEN: usize = 24;
/// The characters of a key shown in the list.
const HINT_LEN: usize = 4;
const ALPHABET: &[u8; 62] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

/// A key of an app as its user sees it: never the key itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppKey {
    pub id: i64,
    /// The device, as "Substreamer · telefono".
    pub name: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
    pub last_ip: Option<String>,
    /// The parameter `c` of the app at its last use.
    pub last_client: Option<String>,
    /// The last characters of the key. None when it does not decrypt: another master key encrypted
    /// it, so the key must be created again.
    pub hint: Option<String>,
}

/// A new key: [`KEY_LEN`] letters and digits, each as likely as the others.
pub fn new_key() -> Zeroizing<String> {
    let mut key = Zeroizing::new(String::with_capacity(KEY_LEN));
    let mut bytes = Zeroizing::new([0u8; 2 * KEY_LEN]);
    while key.len() < KEY_LEN {
        getrandom::fill(bytes.as_mut_slice()).expect("random numbers from the system");
        // 248 is 4 × 62: the bytes above it would make the first characters likelier.
        for &byte in bytes
            .iter()
            .filter(|&&byte| byte < 248)
            .take(KEY_LEN - key.len())
        {
            key.push(char::from(ALPHABET[usize::from(byte % 62)]));
        }
    }
    key
}

/// Where the key of the row `id` is stored.
pub(crate) fn aad(id: i64) -> Aad {
    Aad::new("app_keys", "key_ciphertext", id)
}

/// Creates a key named `name` for `user_id` at `now`: its id and the key, which the user sees only
/// now.
pub async fn create(
    db: &Db,
    master: &MasterKey,
    user_id: i64,
    name: &str,
    now: i64,
) -> sqlx::Result<(i64, Zeroizing<String>)> {
    let key = new_key();
    let lookup = master.lookup(key.as_bytes());
    // The ciphertext is bound to the id of its row, which exists only after the insert.
    let mut tx = db.begin_write().await?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO app_keys (user_id, name, key_ciphertext, key_lookup, created_at)
         VALUES (?, ?, '', ?, ?) RETURNING id AS "id!""#,
        user_id,
        name,
        lookup,
        now
    )
    .fetch_one(&mut *tx)
    .await?;
    let ciphertext = master.encrypt(key.as_bytes(), &aad(id));
    sqlx::query!(
        "UPDATE app_keys SET key_ciphertext = ? WHERE id = ?",
        ciphertext,
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((id, key))
}

/// The keys of `user_id` not revoked, the newest first.
pub async fn list(db: &Db, master: &MasterKey, user_id: i64) -> sqlx::Result<Vec<AppKey>> {
    let rows = sqlx::query!(
        "SELECT id, name, key_ciphertext, created_at, last_used_at, last_ip, last_client
         FROM app_keys WHERE user_id = ? AND revoked_at IS NULL
         ORDER BY created_at DESC, id DESC",
        user_id
    )
    .fetch_all(db.read())
    .await?;
    let keys = rows.into_iter().map(|row| {
        let hint = match master.decrypt(&row.key_ciphertext, &aad(row.id)) {
            Ok(key) => Some(
                String::from_utf8_lossy(&key[key.len().saturating_sub(HINT_LEN)..]).into_owned(),
            ),
            Err(DecryptError::OtherKey) => None,
            Err(DecryptError::Invalid) => {
                tracing::warn!(
                    key = row.id,
                    "a key of an app does not decrypt: it was changed"
                );
                None
            }
        };
        AppKey {
            id: row.id,
            name: row.name,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
            last_ip: row.last_ip,
            last_client: row.last_client,
            hint,
        }
    });
    Ok(keys.collect())
}

/// Revokes the key `id` of `user_id` at `now`: from then on it is refused. True if the key existed
/// and was not revoked yet.
pub async fn revoke(db: &Db, user_id: i64, id: i64, now: i64) -> sqlx::Result<bool> {
    let revoked = sqlx::query!(
        "UPDATE app_keys SET revoked_at = ? WHERE id = ? AND user_id = ? AND revoked_at IS NULL",
        now,
        id,
        user_id
    )
    .execute(db.write())
    .await?;
    Ok(revoked.rows_affected() > 0)
}

#[cfg(test)]
mod tests;
