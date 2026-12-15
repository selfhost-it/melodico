//! The links to a new password: the link holds a random token, the database only its SHA-256, and a
//! link works once, until it expires. See docs/auth.md, "New passwords".

/// Why a link does not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unusable {
    /// No link has this token: it never existed, or a new link replaced it.
    NotFound,
    Expired,
    /// It worked once already.
    Used,
}

/// Whether a link with these times works at `now`.
pub fn check(expires_at: i64, used_at: Option<i64>, now: i64) -> Result<(), Unusable> {
    if used_at.is_some() {
        Err(Unusable::Used)
    } else if expires_at <= now {
        Err(Unusable::Expired)
    } else {
        Ok(())
    }
}
