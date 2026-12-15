//! The sign-in of a request of an app: with the key of the app as `apiKey`, as `u`, `t` and
//! `s`, or as `u` and `p`, never with the account password. See docs/subsonic.md, "Sign-in".

use std::net::IpAddr;

use super::Params;
use super::response::{Code, Error};
use crate::AppState;
use crate::app_auth::{AuthError, Credentials, Verified, authenticate};

/// The key, and its user, that the credentials of `params` sign in, from `ip`. Wrong credentials count towards the
/// limits of the apps (`crate::app_auth`); the parameter `c` and `ip` are recorded with the key.
pub(super) async fn sign_in(
    state: &AppState,
    params: &Params,
    ip: IpAddr,
) -> Result<Verified, Error> {
    let credentials = credentials(params)?;
    let api_key = matches!(credentials, Credentials::ApiKey(_));
    authenticate(state, credentials, ip, params.get("c"))
        .await
        .map_err(|error| match error {
            AuthError::Wrong if api_key => Error::new(Code::InvalidApiKey, "invalid API key"),
            AuthError::Wrong => Error::new(Code::WrongCredentials, "wrong username or password"),
            AuthError::Forbidden => Error::new(
                Code::NotAuthorized,
                "this user may not use the apps: ask an admin for the permission",
            ),
            AuthError::TooManyAttempts(retry) => Error {
                retry_after: Some(retry),
                ..Error::new(Code::Generic, "too many failed attempts: try again later")
            },
            AuthError::Internal => Error::new(Code::Generic, "internal error"),
        })
}

/// The credentials of `params`: `apiKey` alone, or `u` with `p` or with `t` and `s`. Two
/// mechanisms together, or `apiKey` with `u`, are error 43.
fn credentials(params: &Params) -> Result<Credentials<'_>, Error> {
    let [username, password, token, salt, key] =
        ["u", "p", "t", "s", "apiKey"].map(|name| params.get(name));
    let conflict = || {
        Error::new(
            Code::ConflictingMechanisms,
            "multiple conflicting authentication mechanisms provided",
        )
    };
    if let Some(key) = key {
        let alone = [username, password, token, salt]
            .iter()
            .all(Option::is_none);
        return if alone {
            Ok(Credentials::ApiKey(key))
        } else {
            Err(conflict())
        };
    }
    let username = username.ok_or_else(|| Error::missing("u"))?;
    match (password, token, salt) {
        (Some(password), None, None) => Ok(Credentials::Password { username, password }),
        (None, Some(token), Some(salt)) => Ok(Credentials::Token {
            username,
            token,
            salt,
        }),
        (Some(_), _, _) => Err(conflict()),
        (None, None, _) => Err(Error::missing("p")),
        (None, Some(_), None) => Err(Error::missing("s")),
    }
}
