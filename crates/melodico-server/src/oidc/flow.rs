//! The flow of a sign-in through OIDC: authorization code with PKCE (S256), state and nonce. See
//! docs/auth.md, "Sign-in with OIDC".

use std::borrow::Cow;
use std::net::IpAddr;

use axum::extract::{Query, State};
use axum::http::header::{LOCATION, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use melodico_core::metrics::{AuthChannel, AuthResult, metrics};
use melodico_core::users::oidc::{self as accounts, Identity, SignIn};
use openidconnect::core::{CoreAuthenticationFlow, CoreGenderClaim};
use openidconnect::{
    AuthorizationCode, CsrfToken, IdTokenClaims, Nonce, OAuth2TokenResponse, PkceCodeChallenge,
    PkceCodeVerifier, RedirectUrl, Scope, SubjectIdentifier, UserInfoClaims,
};
use serde::Deserialize;
use url::{Position, Url};

use super::cookie::{self, Pending};
use super::{Client, Inner, OtherClaims, chain, send};
use crate::AppState;
use crate::client::ClientIp;
use crate::error::ApiError;
use crate::login::new_session;
use crate::session::now;

/// The query of `GET /api/auth/oidc/start`.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Start {
    /// "Remember this device".
    #[serde(default)]
    remember: bool,
    /// The page to open after the sign-in: a path of this site, else `/`.
    next: Option<String>,
}

/// The query the provider sends back to the callback.
#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Why a sign-in failed, as the code the sign-in page receives in `oidc_error`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    /// The provider has not been found yet.
    Unavailable,
    /// The provider refused the user: its policy does not let the user in.
    Denied,
    /// The user is disabled in melodico.
    Disabled,
    /// No account of melodico for this person: an admin creates it, with the email.
    NoAccount,
    /// Anything else: a wrong state, nonce or audience, an expired sign-in, a provider error.
    Failed,
}

impl Failure {
    fn code(self) -> &'static str {
        match self {
            Failure::Unavailable => "oidc_unavailable",
            Failure::Denied => "oidc_denied",
            Failure::Disabled => "account_disabled",
            Failure::NoAccount => "oidc_no_account",
            Failure::Failed => "oidc_failed",
        }
    }
}

/// `GET /api/auth/oidc/start`: sends the browser to the provider, with a cookie that keeps state,
/// nonce and PKCE verifier until the callback. 404 without `[oidc]`.
#[utoipa::path(
    get,
    path = "/api/auth/oidc/start",
    operation_id = "oidc_start",
    tag = "auth",
    params(Start),
    responses((status = 303, description = "To the provider"))
)]
pub(crate) async fn start(State(state): State<AppState>, Query(start): Query<Start>) -> Response {
    let Some((inner, client)) = state.oidc.parts() else {
        return not_configured();
    };
    let (Some(client), Some(redirect)) = (client, redirect_uri(&state)) else {
        return to_sign_in_page(Failure::Unavailable);
    };
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    // The client asks for `openid` itself.
    let scopes = inner.settings.scopes.iter().filter(|s| *s != "openid");
    let (url, csrf, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scopes(scopes.map(|scope| Scope::new(scope.clone())))
        .set_pkce_challenge(challenge)
        .set_redirect_uri(Cow::Owned(redirect))
        .url();
    let pending = Pending {
        state: csrf.secret().clone(),
        nonce: nonce.secret().clone(),
        pkce_verifier: verifier.secret().clone(),
        remember: start.remember,
        next: local_path(start.next.as_deref()),
        expires_at: now() + cookie::LIFETIME,
    };
    let value = cookie::seal(&pending, &inner.key);
    let mut response = redirect_to(url.as_str());
    response
        .headers_mut()
        .append(SET_COOKIE, cookie::set(&value, state.site.secure_context()));
    response
}

/// `GET /api/auth/oidc/callback`: checks what the provider sent back, signs the user in (linking
/// the account of the verified email at the first sign-in, never creating one) and sends the browser to the `next` of the start; on a failure,
/// to `/login?oidc_error=<code>`. 404 without `[oidc]`.
#[utoipa::path(
    get,
    path = "/api/auth/oidc/callback",
    operation_id = "oidc_callback",
    tag = "auth",
    params(Callback),
    responses((status = 303, description = "To the app, signed in or with oidc_error"))
)]
pub(crate) async fn callback(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Response {
    let Some((inner, client)) = state.oidc.parts() else {
        return not_configured();
    };
    let mut response = match client {
        None => to_sign_in_page(Failure::Unavailable),
        Some(client) => match sign_in(&state, inner, client, ip, &headers, query).await {
            Ok((session, next)) => {
                metrics().authentication(AuthChannel::Oidc, AuthResult::Ok);
                let mut response = redirect_to(&next);
                response.headers_mut().append(SET_COOKIE, session);
                response
            }
            Err(failure) => to_sign_in_page(failure),
        },
    };
    response
        .headers_mut()
        .append(SET_COOKIE, cookie::clear(state.site.secure_context()));
    response
}

/// The checks of the callback, then the user and its session: the session cookie, and the page to
/// open.
async fn sign_in(
    state: &AppState,
    inner: &Inner,
    client: &Client,
    ip: IpAddr,
    headers: &HeaderMap,
    query: Callback,
) -> Result<(HeaderValue, String), Failure> {
    let failed = |reason: &str| {
        tracing::warn!(client_ip = %ip, "OIDC sign-in failed: {reason}");
        Failure::Failed
    };
    let pending = cookie::read(headers)
        .and_then(|value| cookie::open(value, &inner.key, now()))
        .ok_or_else(|| failed("no sign-in in progress, or it expired"))?;
    if let Some(error) = query.error {
        tracing::warn!(client_ip = %ip, error, "the OIDC provider refused the sign-in");
        return Err(if error == "access_denied" {
            Failure::Denied
        } else {
            Failure::Failed
        });
    }
    if query.state.as_deref() != Some(pending.state.as_str()) {
        return Err(failed("the state does not match"));
    }
    let code = query.code.ok_or_else(|| failed("no code"))?;
    let redirect = redirect_uri(state).ok_or(Failure::Unavailable)?;
    let call = |request| send(inner.http.clone(), request, super::Operation::OidcAuth);
    let token = client
        .exchange_code(AuthorizationCode::new(code))
        .map_err(|e| failed(&chain(&e)))?
        .set_pkce_verifier(PkceCodeVerifier::new(pending.pkce_verifier))
        .set_redirect_uri(Cow::Owned(redirect))
        .request_async(&call)
        .await
        .map_err(|e| failed(&format!("token request: {}", chain(&e))))?;
    let mut identity = {
        let id_token = token
            .extra_fields()
            .id_token()
            .ok_or_else(|| failed("no ID token"))?;
        let claims = id_token
            .claims(&client.id_token_verifier(), &Nonce::new(pending.nonce))
            .map_err(|e| failed(&format!("ID token: {}", chain(&e))))?;
        Claims::of_id_token(claims)
    };
    if identity.lacks_something()
        && let Ok(request) = client.user_info(
            token.access_token().clone(),
            Some(SubjectIdentifier::new(identity.subject.clone())),
        )
    {
        let info: Result<UserInfoClaims<OtherClaims, CoreGenderClaim>, _> =
            request.request_async(&call).await;
        match info {
            Ok(info) => identity.complete(&info),
            // The ID token alone then: the rules of the users refuse what it lacks.
            Err(e) => tracing::warn!(
                client_ip = %ip,
                "OIDC userinfo failed, the ID token decides alone: {}",
                chain(&e)
            ),
        }
    }
    let issuer = inner.settings.issuer_url.as_str();
    let account = Identity {
        issuer,
        subject: &identity.subject,
        display_name: identity.name.as_deref(),
        email: identity.email.as_deref(),
        email_verified: identity.email_verified,
    };
    let user_id = match accounts::sign_in(&state.db, account).await {
        Ok(SignIn::Allowed(id)) => id,
        Ok(SignIn::Disabled(id)) => {
            tracing::warn!(user = id, client_ip = %ip, "OIDC sign-in of a disabled user refused");
            return Err(Failure::Disabled);
        }
        Ok(SignIn::NoAccount(reason)) => {
            tracing::warn!(client_ip = %ip, "OIDC sign-in refused: {reason}");
            return Err(Failure::NoAccount);
        }
        Err(e) => return Err(failed(&format!("database: {e}"))),
    };
    let session = new_session(state, user_id, ip, headers, pending.remember, "oidc")
        .await
        .map_err(|_| Failure::Failed)?;
    Ok((session, pending.next))
}

/// What melodico takes of the claims of the user.
struct Claims {
    subject: String,
    name: Option<String>,
    email: Option<String>,
    /// `email_verified`, from where `email` came; false when missing.
    email_verified: bool,
}

impl Claims {
    fn of_id_token(claims: &IdTokenClaims<OtherClaims, CoreGenderClaim>) -> Claims {
        Claims {
            subject: claims.subject().as_str().to_owned(),
            name: claims
                .name()
                .and_then(|name| name.get(None))
                .map(|name| name.as_str().to_owned()),
            email: claims.email().map(|email| email.as_str().to_owned()),
            email_verified: claims.email_verified().unwrap_or(false),
        }
    }

    /// True when the ID token has no email or no name: userinfo may have them.
    fn lacks_something(&self) -> bool {
        self.email.is_none() || self.name.is_none()
    }

    /// Takes from userinfo what the ID token did not have: the email with its `email_verified`.
    fn complete(&mut self, info: &UserInfoClaims<OtherClaims, CoreGenderClaim>) {
        if self.name.is_none() {
            self.name = info
                .name()
                .and_then(|name| name.get(None))
                .map(|name| name.as_str().to_owned());
        }
        if self.email.is_none() {
            self.email = info.email().map(|email| email.as_str().to_owned());
            self.email_verified = info.email_verified().unwrap_or(false);
        }
    }
}

/// `{public_url}/api/auth/oidc/callback`.
fn redirect_uri(state: &AppState) -> Option<RedirectUrl> {
    let url = state
        .site
        .public_url
        .as_ref()?
        .join("/api/auth/oidc/callback")
        .ok()?;
    Some(RedirectUrl::from_url(url))
}

/// `next` when it is a path of this site, else `/`. The URL parser decides, as the browser's would:
/// it drops tabs and newlines and reads `\` as `/`, so `/\t/evil.example` is another host.
fn local_path(next: Option<&str>) -> String {
    let site = Url::parse("http://melodico.invalid/").expect("a valid URL");
    match next
        .filter(|next| next.starts_with('/'))
        .map(|next| site.join(next))
    {
        Some(Ok(url)) if url.origin() == site.origin() => {
            url[Position::BeforePath..Position::AfterQuery].to_owned()
        }
        _ => "/".to_owned(),
    }
}

fn redirect_to(location: &str) -> Response {
    match HeaderValue::from_str(location) {
        Ok(location) => (StatusCode::SEE_OTHER, [(LOCATION, location)]).into_response(),
        Err(e) => ApiError::internal(e).into_response(),
    }
}

/// To the sign-in page of the app, with the code of `failure`.
fn to_sign_in_page(failure: Failure) -> Response {
    let result = match failure {
        Failure::Denied | Failure::NoAccount | Failure::Disabled => AuthResult::Denied,
        Failure::Unavailable | Failure::Failed => AuthResult::Error,
    };
    metrics().authentication(AuthChannel::Oidc, result);
    redirect_to(&format!("/login?oidc_error={}", failure.code()))
}

fn not_configured() -> Response {
    metrics().authentication(AuthChannel::Oidc, AuthResult::Error);
    ApiError::new(
        StatusCode::NOT_FOUND,
        "not_found",
        "sign-in through OIDC is not configured",
    )
    .into_response()
}
