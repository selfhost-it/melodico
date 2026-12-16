//! Passwords: Argon2id with the OWASP parameters (19 MiB, 2 passes, 1 lane), stored as a PHC
//! string that names its parameters. Hashing takes tens of milliseconds of CPU: async code calls
//! the `*_blocking` functions, which run it on tokio's blocking threads. `examples/password_timing.rs`
//! measures the time it takes.

use std::fmt;
use std::sync::{Arc, LazyLock};

use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use tokio::sync::Semaphore;

/// Memory in KiB, passes and lanes: OWASP's first choice for Argon2id.
const M_COST: u32 = 19 * 1024;
const T_COST: u32 = 2;
const P_COST: u32 = 1;

/// The shortest password, in characters.
pub const MIN_LENGTH: usize = 10;
/// The longest password, in characters.
pub const MAX_LENGTH: usize = 128;

/// Why a new password is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weak {
    /// Fewer than [`MIN_LENGTH`] characters.
    TooShort,
    /// More than [`MAX_LENGTH`] characters.
    TooLong,
    /// The username, in any case.
    SameAsUsername,
}

impl fmt::Display for Weak {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Weak::TooShort => write!(f, "the password needs at least {MIN_LENGTH} characters"),
            Weak::TooLong => write!(f, "the password has more than {MAX_LENGTH} characters"),
            Weak::SameAsUsername => f.write_str("the password is the username"),
        }
    }
}

/// The outcome of a verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verified {
    Wrong,
    /// Right; `rehash` when the hash has other parameters than today's, so it must be replaced.
    Right {
        rehash: bool,
    },
}

/// The hash checked when there is none (an unknown user, a user of OIDC only), so the answer takes
/// as long as for a wrong password.
static DUMMY: LazyLock<String> = LazyLock::new(|| hash("not the password of anybody"));

fn argon2() -> Argon2<'static> {
    let params = Params::new(M_COST, T_COST, P_COST, None).expect("valid Argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Checks the rules of a new password of `username`.
pub fn check(password: &str, username: &str) -> Result<(), Weak> {
    let length = password.chars().count();
    if length < MIN_LENGTH {
        Err(Weak::TooShort)
    } else if length > MAX_LENGTH {
        Err(Weak::TooLong)
    } else if password.to_lowercase() == username.to_lowercase() {
        Err(Weak::SameAsUsername)
    } else {
        Ok(())
    }
}

/// The PHC string of `password` with a new random salt: `$argon2id$v=19$m=19456,t=2,p=1$…`.
pub fn hash(password: &str) -> String {
    argon2()
        .hash_password(password.as_bytes())
        .expect("Argon2id hashes any password")
        .to_string()
}

/// Checks `password` against `hash`, with the parameters the hash names. Without a hash, it does
/// the same work and answers `Wrong`.
pub fn verify(password: &str, hash: Option<&str>) -> Verified {
    let Some(hash) = hash else {
        let _ = argon2().verify_password(password.as_bytes(), DUMMY.as_str());
        return Verified::Wrong;
    };
    if argon2().verify_password(password.as_bytes(), hash).is_err() {
        return Verified::Wrong;
    }
    let current = format!("$argon2id$v=19$m={M_COST},t={T_COST},p={P_COST}$");
    Verified::Right {
        rehash: !hash.starts_with(&current),
    }
}

/// The hashes computed at once: each takes 19 MiB ([`M_COST`]) and a core, so a burst of sign-ins
/// waits its turn instead of filling the memory. The last of 12 waits for about 6 hashes in a row,
/// of 14 ms each.
const HASHES_AT_ONCE: usize = 2;
static AT_ONCE: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(HASHES_AT_ONCE)));

/// `work` on a blocking thread, once one of `turns` is free.
async fn in_turn<T: Send + 'static>(
    turns: &Arc<Semaphore>,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let turn = Arc::clone(turns)
        .acquire_owned()
        .await
        .expect("never closed");
    // The blocking task holds the turn: a cancelled caller does not end the hash.
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        work()
    })
    .await
    .expect("hashing does not panic")
}

/// [`hash`] on a blocking thread, at most [`HASHES_AT_ONCE`] at a time.
pub async fn hash_blocking(password: String) -> String {
    in_turn(&AT_ONCE, move || hash(&password)).await
}

/// [`verify`] on a blocking thread, at most [`HASHES_AT_ONCE`] at a time.
pub async fn verify_blocking(password: String, hash: Option<String>) -> Verified {
    in_turn(&AT_ONCE, move || verify(&password, hash.as_deref())).await
}

#[cfg(test)]
mod tests;
