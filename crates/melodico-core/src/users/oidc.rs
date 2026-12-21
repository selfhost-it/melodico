//! Users of an OIDC provider: found by issuer and subject, or linked at their first sign-in to the one
//! account without a link that has their verified email, unless it is disabled. No sign-in creates a
//! user, and none changes a role. See docs/auth.md, "Sign-in with OIDC".

use super::admin;
use crate::db::Db;

/// Who the provider says signed in.
#[derive(Clone, Copy, Debug)]
pub struct Identity<'a> {
    pub issuer: &'a str,
    pub subject: &'a str,
    /// `name`, if any.
    pub display_name: Option<&'a str>,
    pub email: Option<&'a str>,
    /// `email_verified`, from the same token or userinfo as `email`; false when missing.
    pub email_verified: bool,
}

/// The outcome of a sign-in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignIn {
    /// The user `id` may sign in.
    Allowed(i64),
    /// The user `id` is disabled in melodico.
    Disabled(i64),
    /// No account for this identity, for the reason given: nobody signs in.
    NoAccount(&'static str),
}

/// Signs in the user linked to the issuer and subject of `identity`. Without one, links the only
/// account without a link whose email is the verified email of `identity` (ASCII case aside), and
/// signs it in; else refuses. A disabled account is refused without being linked or changed.
///
/// The name and the email follow the provider at each sign-in; one the provider does not send stays
/// as it is. The role, the username and the password stay as they are.
pub async fn sign_in(db: &Db, identity: Identity<'_>) -> sqlx::Result<SignIn> {
    if let Some(found) = update(db, identity).await? {
        return Ok(found);
    }
    let email = match identity.email {
        Some(email) if identity.email_verified => email,
        Some(_) => return Ok(SignIn::NoAccount("the email is not verified")),
        None => return Ok(SignIn::NoAccount("no email")),
    };
    let disabled = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM users
           WHERE disabled = 1 AND oidc_subject IS NULL AND email = ?1 COLLATE NOCASE
             AND (SELECT count(*) FROM users
                  WHERE oidc_subject IS NULL AND email = ?1 COLLATE NOCASE) = 1"#,
        email
    )
    .fetch_optional(db.read())
    .await?;
    if let Some(id) = disabled {
        return Ok(SignIn::Disabled(id));
    }
    let linked = sqlx::query_scalar!(
        "UPDATE users SET oidc_issuer = ?1, oidc_subject = ?2, oidc_linked_at = unixepoch()
         WHERE oidc_subject IS NULL AND disabled = 0 AND email = ?3 COLLATE NOCASE
           AND (SELECT count(*) FROM users
                WHERE oidc_subject IS NULL AND email = ?3 COLLATE NOCASE) = 1
         RETURNING id",
        identity.issuer,
        identity.subject,
        email
    )
    .fetch_optional(db.write())
    .await?;
    if let Some(id) = linked {
        tracing::info!(
            user = id,
            "user linked to its OIDC identity at its first sign-in"
        );
    }
    // Linked now, by this request or by another one at the same time.
    if let Some(found) = update(db, identity).await? {
        return Ok(found);
    }
    Ok(SignIn::NoAccount(
        "no single account without a link has this email",
    ))
}

/// Updates the user of `identity`, if it exists: its name and email, when the provider sent them.
async fn update(db: &Db, identity: Identity<'_>) -> sqlx::Result<Option<SignIn>> {
    let found = sqlx::query!(
        r#"UPDATE users
           SET display_name = COALESCE(?1, display_name),
               email = COALESCE(?2, email)
           WHERE oidc_issuer = ?3 AND oidc_subject = ?4
           RETURNING id, disabled AS "disabled: bool""#,
        identity.display_name,
        identity.email,
        identity.issuer,
        identity.subject
    )
    .fetch_optional(db.write())
    .await?;
    Ok(found.map(|user| {
        if user.disabled {
            SignIn::Disabled(user.id)
        } else {
            SignIn::Allowed(user.id)
        }
    }))
}

/// The outcome of an admin's request to remove an OIDC identity.
pub enum Unlink {
    NoLocalPassword,
    NotLinked,
    Removed {
        issuer: Option<String>,
        subject: String,
    },
}

/// Keep sessions and require a local password. SQLite's RETURNING sees the new values,
/// so read the previous identity under the same write lock that protects the update.
pub async fn unlink(db: &Db, id: i64) -> Result<Unlink, admin::Error> {
    let mut tx = db.begin_write().await?;
    let user = sqlx::query!(
        r#"SELECT oidc_issuer, oidc_subject, password_hash IS NOT NULL AS "local!: bool"
           FROM users WHERE id = ?"#,
        id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(admin::Error::NotFound)?;
    if !user.local {
        return Ok(Unlink::NoLocalPassword);
    }
    let Some(subject) = user.oidc_subject else {
        return Ok(Unlink::NotLinked);
    };
    sqlx::query!(
        "UPDATE users SET oidc_issuer = NULL, oidc_subject = NULL, oidc_linked_at = NULL
         WHERE id = ? AND password_hash IS NOT NULL AND oidc_subject IS NOT NULL",
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Unlink::Removed {
        issuer: user.oidc_issuer,
        subject,
    })
}

#[cfg(test)]
mod tests;
