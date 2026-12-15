//! Checks the credentials of a Subsonic app, for the API of the apps. Only the
//! keys of the apps sign in: the account password never does. See docs/auth.md, "Keys for the apps".

use md5::{Digest, Md5};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use super::aad;
use crate::access::{Access, Libraries, Permission};
use crate::crypto::MasterKey;
use crate::db::Db;
use crate::users;

/// A key records its use at most this often, in seconds.
pub const TOUCH_EVERY: i64 = 60;
/// The longest name of an app kept, in characters.
const CLIENT_LIMIT: usize = 100;

/// What an app sends to sign in. No `Debug`: it holds a secret.
#[derive(Clone, Copy)]
pub enum Credentials<'a> {
    /// `apiKey`, of `OpenSubsonic`.
    ApiKey(&'a str),
    /// `u`, `t` and `s`: `t` is the hex MD5 of the key followed by the salt `s`.
    Token {
        username: &'a str,
        token: &'a str,
        salt: &'a str,
    },
    /// `u` and `p`: the key, in clear or as `enc:` and its hex.
    Password {
        username: &'a str,
        password: &'a str,
    },
}

impl Credentials<'_> {
    /// The user the credentials name; none for an `apiKey`.
    pub fn username(&self) -> Option<&str> {
        match *self {
            Credentials::ApiKey(_) => None,
            Credentials::Token { username, .. } | Credentials::Password { username, .. } => {
                Some(username)
            }
        }
    }
}

/// A use of a key: recorded with it, at most once every [`TOUCH_EVERY`] seconds.
#[derive(Clone, Copy, Debug)]
pub struct Use<'a> {
    pub ip: Option<&'a str>,
    /// The parameter `c` of the app.
    pub client: Option<&'a str>,
    /// Unix seconds.
    pub now: i64,
}

/// The key that signs the request in, with what its user may do and see now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    pub user_id: i64,
    pub key_id: i64,
    pub access: Access,
}

/// Why credentials are refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// No key matches: an unknown user, a wrong or revoked key, a disabled user, a password.
    Wrong,
    /// The key is right, but its user no longer has the permission `app_access`.
    Forbidden,
}

/// A key not revoked of a user not disabled, with the user's rights.
pub(super) struct Candidate {
    pub(super) id: i64,
    pub(super) user_id: i64,
    pub(super) key_ciphertext: String,
    pub(super) last_used_at: Option<i64>,
    pub(super) role: String,
    pub(super) perm_overrides: String,
    pub(super) lib_music: bool,
    pub(super) lib_audiobooks: bool,
    pub(super) lib_radio: bool,
    pub(super) max_quality: String,
}

/// What the user of `key` may do and see now; refused without the permission `app_access`.
pub(super) fn rights(key: &Candidate) -> sqlx::Result<Result<Access, Refused>> {
    let libraries = Libraries {
        music: key.lib_music,
        audiobooks: key.lib_audiobooks,
        radio: key.lib_radio,
    };
    let access = users::access(&key.role, &key.perm_overrides, libraries, &key.max_quality)?;
    if access.permissions.contains(Permission::AppAccess) {
        Ok(Ok(access))
    } else {
        Ok(Err(Refused::Forbidden))
    }
}

/// The key that `credentials` sign in with, or why they are refused. A use is recorded with the key.
pub async fn verify(
    db: &Db,
    master: &MasterKey,
    credentials: Credentials<'_>,
    from: Use<'_>,
) -> sqlx::Result<Result<Verified, Refused>> {
    let candidates = match credentials {
        Credentials::ApiKey(key) => by_lookup(db, &master.lookup(key.as_bytes())).await?,
        Credentials::Token { username, .. } | Credentials::Password { username, .. } => {
            of_user(db, username).await?
        }
    };
    let Some(key) = matching(master, credentials, candidates) else {
        return Ok(Err(Refused::Wrong));
    };
    let access = match rights(&key)? {
        Ok(access) => access,
        Err(refused) => return Ok(Err(refused)),
    };
    if key
        .last_used_at
        .is_none_or(|used| from.now - used >= TOUCH_EVERY)
    {
        touch(db, key.id, from).await?;
    }
    Ok(Ok(Verified {
        user_id: key.user_id,
        key_id: key.id,
        access,
    }))
}

/// The candidate that `credentials` match. Every comparison takes the same time whatever the bytes.
fn matching(
    master: &MasterKey,
    credentials: Credentials<'_>,
    candidates: Vec<Candidate>,
) -> Option<Candidate> {
    let given: Zeroizing<Vec<u8>> = match credentials {
        // Found by its lookup value: the key is right.
        Credentials::ApiKey(_) => return candidates.into_iter().next(),
        Credentials::Token { token, .. } => Zeroizing::new(hex::decode(token).ok()?),
        Credentials::Password { password, .. } => match password.strip_prefix("enc:") {
            Some(encoded) => Zeroizing::new(hex::decode(encoded).ok()?),
            None => Zeroizing::new(password.as_bytes().to_vec()),
        },
    };
    candidates.into_iter().find(|candidate| {
        // A key of another master key cannot match: it must be created again.
        let Ok(key) = master.decrypt(&candidate.key_ciphertext, &aad(candidate.id)) else {
            return false;
        };
        let expected = match credentials {
            Credentials::Token { salt, .. } => {
                let digest = Md5::new()
                    .chain_update(key.as_slice())
                    .chain_update(salt.as_bytes())
                    .finalize();
                Zeroizing::new(digest.to_vec())
            }
            _ => key,
        };
        bool::from(expected.as_slice().ct_eq(given.as_slice()))
    })
}

/// The key with the lookup value `lookup`, if it is not revoked and its user is not disabled.
async fn by_lookup(db: &Db, lookup: &str) -> sqlx::Result<Vec<Candidate>> {
    sqlx::query_as!(
        Candidate,
        r#"SELECT k.id, k.user_id, k.key_ciphertext, k.last_used_at, u.role, u.perm_overrides,
                  u.lib_music AS "lib_music: bool", u.lib_audiobooks AS "lib_audiobooks: bool",
                  u.lib_radio AS "lib_radio: bool", u.max_quality
           FROM app_keys k JOIN users u ON u.id = k.user_id
           WHERE k.key_lookup = ? AND k.revoked_at IS NULL AND u.disabled = 0"#,
        lookup
    )
    .fetch_all(db.read())
    .await
}

/// The keys not revoked of `username`, in any case, if the user is not disabled.
async fn of_user(db: &Db, username: &str) -> sqlx::Result<Vec<Candidate>> {
    sqlx::query_as!(
        Candidate,
        r#"SELECT k.id, k.user_id, k.key_ciphertext, k.last_used_at, u.role, u.perm_overrides,
                  u.lib_music AS "lib_music: bool", u.lib_audiobooks AS "lib_audiobooks: bool",
                  u.lib_radio AS "lib_radio: bool", u.max_quality
           FROM app_keys k JOIN users u ON u.id = k.user_id
           WHERE u.username = ? AND k.revoked_at IS NULL AND u.disabled = 0"#,
        username
    )
    .fetch_all(db.read())
    .await
}

/// Records a use of the key `id`.
async fn touch(db: &Db, id: i64, from: Use<'_>) -> sqlx::Result<()> {
    let client = from
        .client
        .map(|client| client.chars().take(CLIENT_LIMIT).collect::<String>());
    sqlx::query!(
        "UPDATE app_keys SET last_used_at = ?, last_ip = ?, last_client = ? WHERE id = ?",
        from.now,
        from.ip,
        client,
        id
    )
    .execute(db.write())
    .await
    .map(|_| ())
}

#[cfg(test)]
mod tests;
