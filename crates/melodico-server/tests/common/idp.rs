//! A fake OIDC provider in the process of the tests: discovery, keys, authorization, token and
//! userinfo endpoints, signing with a test RSA key. It answers on 127.0.0.1 only: no test of OIDC
//! needs the network. Each authorization is granted at once to the person of [`Idp::sign_in_as`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::{Form, Query, State};
use axum::http::header::{AUTHORIZATION, LOCATION};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use melodico_core::config;
use melodico_core::db::Db;
use melodico_server::oidc::{Oidc, OtherClaims};
use openidconnect::core::{
    CoreGenderClaim, CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm,
    CoreRsaPrivateSigningKey,
};
use openidconnect::{IdToken, IdTokenClaims, JsonWebKeyId, JsonWebKeySet, PrivateSigningKey};
use reqwest::cookie::Jar;
use reqwest::redirect::Policy;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use url::Url;

use super::now;

pub const CLIENT_ID: &str = "melodico";
pub const CLIENT_SECRET: &str = "test-client-secret";
/// A key for these tests only, made with `openssl genrsa -traditional 2048`.
const KEY: &str = include_str!("../fixtures/oidc-idp-key.pem");

/// The person who signs in, as the provider knows them.
#[derive(Clone, Debug)]
pub struct Person {
    pub subject: String,
    pub username: Option<String>,
    pub name: Option<String>,
    pub email: Option<String>,
    pub email_verified: bool,
}

impl Person {
    /// `username` with the subject `sub-<username>` and the verified email `<username>@example.org`.
    pub fn new(username: &str) -> Person {
        Person {
            subject: format!("sub-{username}"),
            username: Some(username.to_owned()),
            name: Some(format!("{username} (Authentik)")),
            email: Some(format!("{username}@example.org")),
            email_verified: true,
        }
    }
}

/// What the provider does wrong, or differently, on purpose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quirk {
    #[default]
    None,
    /// The ID token carries another nonce.
    WrongNonce,
    /// The ID token is for another client.
    WrongAudience,
    /// The policy refuses the person: `error=access_denied`.
    Deny,
    /// The email and `email_verified` are only in userinfo, not in the ID token.
    EmailOnlyInUserinfo,
    /// Userinfo answers 500.
    UserinfoFails,
}

/// An authorization waiting for its code to be exchanged.
struct Grant {
    nonce: Option<String>,
    challenge: String,
    redirect_uri: String,
    person: Person,
}

struct Shared {
    issuer: String,
    key: CoreRsaPrivateSigningKey,
    person: Person,
    quirk: Quirk,
    grants: HashMap<String, Grant>,
    tokens: HashMap<String, Person>,
    next: u64,
}

type Provider = Arc<Mutex<Shared>>;

/// A running fake provider; it stops when dropped.
pub struct Idp {
    /// `http://127.0.0.1:<port>/`.
    pub issuer: String,
    shared: Provider,
    server: JoinHandle<()>,
}

impl Idp {
    /// Starts the provider; `mario` signs in until [`Idp::sign_in_as`] says otherwise.
    pub async fn start() -> Idp {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let issuer = format!("http://{}/", listener.local_addr().unwrap());
        let key = CoreRsaPrivateSigningKey::from_pem(KEY, Some(JsonWebKeyId::new("test".into())))
            .unwrap();
        let shared = Arc::new(Mutex::new(Shared {
            issuer: issuer.clone(),
            key,
            person: Person::new("mario"),
            quirk: Quirk::None,
            grants: HashMap::new(),
            tokens: HashMap::new(),
            next: 0,
        }));
        let app = Router::new()
            .route("/.well-known/openid-configuration", get(discovery))
            .route("/jwks", get(jwks))
            .route("/authorize", get(authorize))
            .route("/token", post(token))
            .route("/userinfo", get(userinfo))
            .with_state(shared.clone());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Idp {
            issuer,
            shared,
            server,
        }
    }

    pub fn sign_in_as(&self, person: Person) {
        self.shared.lock().unwrap().person = person;
    }

    pub fn set_quirk(&self, quirk: Quirk) {
        self.shared.lock().unwrap().quirk = quirk;
    }

    /// The `[oidc]` section of melodico for this provider.
    pub fn settings(&self) -> config::Oidc {
        config::Oidc {
            issuer_url: self.issuer.parse().unwrap(),
            client_id: CLIENT_ID.to_owned(),
            client_secret: None,
            client_secret_file: None,
            display_name: "Authentik".to_owned(),
            scopes: ["openid", "profile", "email"].map(str::to_owned).to_vec(),
        }
    }

    /// OIDC of melodico with this provider, found by discovery.
    pub async fn oidc(&self) -> Oidc {
        let oidc = Oidc::new(self.settings(), CLIENT_SECRET.to_owned());
        oidc.discover().await.unwrap();
        oidc
    }
}

impl Drop for Idp {
    fn drop(&mut self) {
        self.server.abort();
    }
}

/// The account that an admin created for `username`, with `role`, `password_hash` and the email
/// `<username>@example.org` of [`Person::new`]: its id.
pub async fn account(db: &Db, username: &str, role: &str, password_hash: Option<&str>) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO users (username, display_name, email, role, password_hash)
         VALUES (?1, ?1, ?1 || '@example.org', ?2, ?3) RETURNING id",
    )
    .bind(username)
    .bind(role)
    .bind(password_hash)
    .fetch_one(db.write())
    .await
    .unwrap()
}

/// A browser: it keeps cookies and shows each redirect instead of following it.
pub fn browser() -> reqwest::Client {
    melodico_providers::install_crypto_provider();
    reqwest::Client::builder()
        .cookie_provider(Arc::new(Jar::default()))
        .redirect(Policy::none())
        .no_proxy()
        .build()
        .unwrap()
}

/// The `Location` of a redirect.
pub fn location(response: &reqwest::Response) -> String {
    assert_eq!(response.status(), 303, "a redirect");
    response.headers()[LOCATION].to_str().unwrap().to_owned()
}

/// Starts a sign-in at `url` (the start of melodico) with `browser` and follows it through the
/// provider: the URL of the callback that the provider sends the browser back to.
pub async fn to_callback(browser: &reqwest::Client, url: &str) -> Url {
    let start = browser.get(url).send().await.unwrap();
    let at_provider = browser.get(location(&start)).send().await.unwrap();
    location(&at_provider).parse().unwrap()
}

/// Goes back to melodico at `callback`: where melodico sends the browser then.
pub async fn finish(browser: &reqwest::Client, callback: Url) -> String {
    location(&browser.get(callback).send().await.unwrap())
}

fn bad_request(error: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response()
}

async fn discovery(State(shared): State<Provider>) -> Json<Value> {
    let issuer = shared.lock().unwrap().issuer.clone();
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}authorize"),
        "token_endpoint": format!("{issuer}token"),
        "userinfo_endpoint": format!("{issuer}userinfo"),
        "jwks_uri": format!("{issuer}jwks"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256"],
        "scopes_supported": ["openid", "profile", "email"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic"],
        "code_challenge_methods_supported": ["S256"],
    }))
}

async fn jwks(State(shared): State<Provider>) -> Json<Value> {
    let key = shared.lock().unwrap().key.as_verification_key();
    Json(serde_json::to_value(JsonWebKeySet::new(vec![key])).unwrap())
}

async fn authorize(
    State(shared): State<Provider>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let get = |name: &str| query.get(name).cloned().unwrap_or_default();
    if get("client_id") != CLIENT_ID
        || get("response_type") != "code"
        || get("code_challenge_method") != "S256"
    {
        return bad_request("invalid_request");
    }
    let mut shared = shared.lock().unwrap();
    let mut back: Url = get("redirect_uri").parse().unwrap();
    if shared.quirk == Quirk::Deny {
        back.query_pairs_mut()
            .append_pair("error", "access_denied")
            .append_pair("state", &get("state"));
    } else {
        shared.next += 1;
        let code = format!("code-{}", shared.next);
        let grant = Grant {
            nonce: query.get("nonce").cloned(),
            challenge: get("code_challenge"),
            redirect_uri: get("redirect_uri"),
            person: shared.person.clone(),
        };
        shared.grants.insert(code.clone(), grant);
        back.query_pairs_mut()
            .append_pair("code", &code)
            .append_pair("state", &get("state"));
    }
    (StatusCode::SEE_OTHER, [(LOCATION, back.to_string())]).into_response()
}

async fn token(
    State(shared): State<Provider>,
    headers: HeaderMap,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let basic = format!(
        "Basic {}",
        STANDARD.encode(format!("{CLIENT_ID}:{CLIENT_SECRET}"))
    );
    if headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(basic.as_str()) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_client" })),
        )
            .into_response();
    }
    let get = |name: &str| form.get(name).cloned().unwrap_or_default();
    let mut shared = shared.lock().unwrap();
    let Some(grant) = shared.grants.remove(&get("code")) else {
        return bad_request("invalid_grant");
    };
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(get("code_verifier").as_bytes()));
    if get("grant_type") != "authorization_code"
        || get("redirect_uri") != grant.redirect_uri
        || challenge != grant.challenge
    {
        return bad_request("invalid_grant");
    }
    let quirk = shared.quirk;
    let person = grant.person;
    let mut claims = json!({
        "iss": shared.issuer,
        "aud": [if quirk == Quirk::WrongAudience { "someone-else" } else { CLIENT_ID }],
        "exp": now() + 300,
        "iat": now(),
        "sub": person.subject,
        "nonce": if quirk == Quirk::WrongNonce { Some("another-nonce".to_owned()) } else { grant.nonce },
        "preferred_username": person.username,
        "name": person.name,
    });
    if quirk != Quirk::EmailOnlyInUserinfo {
        claims["email"] = json!(person.email);
        claims["email_verified"] = json!(person.email_verified);
    }
    // A claim the person lacks is left out, as a provider does.
    claims.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    let claims: IdTokenClaims<OtherClaims, CoreGenderClaim> =
        serde_json::from_value(claims).unwrap();
    let id_token = IdToken::<
        OtherClaims,
        CoreGenderClaim,
        CoreJweContentEncryptionAlgorithm,
        CoreJwsSigningAlgorithm,
    >::new(
        claims,
        &shared.key,
        CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
        None,
        None,
    )
    .unwrap();
    shared.next += 1;
    let access_token = format!("access-{}", shared.next);
    shared.tokens.insert(access_token.clone(), person);
    Json(json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": 300,
        "id_token": id_token.to_string(),
    }))
    .into_response()
}

async fn userinfo(State(shared): State<Provider>, headers: HeaderMap) -> Response {
    let token = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    let shared = shared.lock().unwrap();
    if shared.quirk == Quirk::UserinfoFails {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Some(person) = shared.tokens.get(token) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_token" })),
        )
            .into_response();
    };
    let mut claims = json!({
        "sub": person.subject,
        "preferred_username": person.username,
        "name": person.name,
        "email": person.email,
        "email_verified": person.email_verified,
    });
    claims.as_object_mut().unwrap().retain(|_, v| !v.is_null());
    Json(claims).into_response()
}
