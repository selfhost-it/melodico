//! Sign-in through an OIDC provider such as Authentik: the client, found by discovery, and its HTTP.
//! The flow (`/api/auth/oidc/start`, `/api/auth/oidc/callback`) is in `flow`. See docs/auth.md,
//! "Sign-in with OIDC".

mod cookie;
pub(crate) mod flow;

use std::error::Error;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use melodico_core::config::{self, Config};
use melodico_core::metrics::providers::{Call, Operation, Outcome};
use openidconnect::core::{
    CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
    CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreProviderMetadata,
    CoreRevocableToken, CoreRevocationErrorResponse, CoreTokenIntrospectionResponse, CoreTokenType,
};
use openidconnect::{
    AdditionalClaims, ClientId, ClientSecret, DiscoveryError, EmptyExtraTokenFields,
    EndpointMaybeSet, EndpointNotSet, EndpointSet, HttpRequest, HttpResponse, IdTokenFields,
    IssuerUrl, StandardErrorResponse, StandardTokenResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

pub(crate) use flow::{callback, start};

/// The longest wait between two discoveries that failed.
const MAX_WAIT: Duration = Duration::from_secs(300);

/// The claims of a token beyond the standard ones: melodico reads none of them.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct OtherClaims(pub Map<String, Value>);

impl AdditionalClaims for OtherClaims {}

type IdFields = IdTokenFields<
    OtherClaims,
    EmptyExtraTokenFields,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;

/// The client of the provider, as discovery builds it.
type Client = openidconnect::Client<
    OtherClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    StandardTokenResponse<IdFields, CoreTokenType>,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// Sign-in through OIDC: none without an `[oidc]` section. It works once discovery has found the
/// provider.
#[derive(Clone, Default)]
pub struct Oidc(Option<Arc<Inner>>);

struct Inner {
    settings: config::Oidc,
    secret: ClientSecret,
    client: OnceLock<Client>,
    http: reqwest::Client,
    /// Signs the cookie of a sign-in in progress; a new one at each start.
    key: [u8; 32],
}

impl Oidc {
    /// OIDC as `config` sets it, with the client secret of `MELODICO_OIDC__CLIENT_SECRET` or of
    /// `oidc.client_secret_file`. An error stops the start.
    pub fn from_config(config: &Config) -> Result<Oidc, String> {
        let Some(settings) = &config.oidc else {
            return Ok(Oidc::default());
        };
        if config.public_url.is_none() {
            return Err("oidc needs public_url: the provider sends users back to it".to_owned());
        }
        let secret = match (&settings.client_secret, &settings.client_secret_file) {
            (Some(secret), _) => secret.expose().to_owned(),
            (None, Some(file)) => {
                let secret = std::fs::read_to_string(file)
                    .map_err(|e| format!("oidc.client_secret_file: {}: {e}", file.display()))?;
                let secret = secret.trim();
                if secret.is_empty() {
                    return Err(format!(
                        "oidc.client_secret_file: {} is empty",
                        file.display()
                    ));
                }
                secret.to_owned()
            }
            (None, None) => {
                return Err(
                    "oidc.client_secret: missing: set MELODICO_OIDC__CLIENT_SECRET or \
                     oidc.client_secret_file"
                        .to_owned(),
                );
            }
        };
        Ok(Oidc::new(settings.clone(), secret))
    }

    /// OIDC with `settings` and the client secret, before discovery.
    pub fn new(settings: config::Oidc, client_secret: String) -> Oidc {
        melodico_providers::install_crypto_provider();
        // Following redirects would open the client to SSRF.
        let http = reqwest::Client::builder()
            .user_agent(concat!("melodico/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .expect("an HTTP client with the default TLS settings");
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).expect("random numbers from the system");
        Oidc(Some(Arc::new(Inner {
            settings,
            secret: ClientSecret::new(client_secret),
            client: OnceLock::new(),
            http,
            key,
        })))
    }

    pub(crate) fn issuer_url(&self) -> Option<&str> {
        Some(self.0.as_ref()?.settings.issuer_url.as_str())
    }

    pub(crate) fn client_id(&self) -> Option<&str> {
        Some(&self.0.as_ref()?.settings.client_id)
    }

    /// True with an `[oidc]` section.
    pub fn is_configured(&self) -> bool {
        self.0.is_some()
    }

    /// The name of the provider on the sign-in page, once it can be used.
    pub fn display_name(&self) -> Option<&str> {
        let inner = self.0.as_deref()?;
        inner.client.get()?;
        Some(&inner.settings.display_name)
    }

    /// Reads the discovery document and the keys of the provider, once.
    pub async fn discover(&self) -> Result<(), String> {
        self.discover_client().await.map_err(|e| chain(&e))
    }

    /// Monitoring under Settings → AI and services repeats discovery and returns `None` without
    /// `[oidc]`. The first sign-in checks the client secret.
    pub async fn check(&self) -> Option<Result<(), String>> {
        let inner = self.0.as_deref()?;
        let checked = self.discover_client().await;
        Some(checked.map_err(|e| explain(&inner.settings.issuer_url, &e)))
    }

    async fn discover_client(&self) -> Result<(), DiscoveryError<reqwest::Error>> {
        let Some(inner) = self.0.as_deref() else {
            return Ok(());
        };
        let issuer = IssuerUrl::from_url(inner.settings.issuer_url.clone());
        let call = |request| send(inner.http.clone(), request, Operation::OidcCheck);
        let metadata = CoreProviderMetadata::discover_async(issuer, &call).await?;
        let client = Client::from_provider_metadata(
            metadata,
            ClientId::new(inner.settings.client_id.clone()),
            Some(inner.secret.clone()),
        );
        // shortcut: the keys are read once, so a provider that rotates its signing key needs a
        // restart of melodico; read them again when a signature does not verify if that happens.
        let _ = inner.client.set(client);
        Ok(())
    }

    /// Tries discovery until it works or `stopping` is cancelled, waiting 1 s after the first
    /// failure and twice as long after each next one, 5 minutes at most. Until then sign-in through
    /// OIDC is off.
    pub async fn keep_discovering(self, stopping: CancellationToken) {
        let Some(inner) = self.0.as_deref() else {
            return;
        };
        let mut wait = Duration::from_secs(1);
        loop {
            match self.discover().await {
                Ok(()) => {
                    tracing::info!(issuer = %inner.settings.issuer_url, "OIDC provider found");
                    return;
                }
                Err(e) => tracing::warn!(
                    issuer = %inner.settings.issuer_url,
                    error = %e,
                    retry_in_seconds = wait.as_secs(),
                    "OIDC discovery failed: sign-in with {} is off until it works",
                    inner.settings.display_name
                ),
            }
            tokio::select! {
                () = stopping.cancelled() => return,
                () = tokio::time::sleep(wait) => {}
            }
            wait = (wait * 2).min(MAX_WAIT);
        }
    }

    /// The settings, the client and the cookie key; none without `[oidc]`, and no client before
    /// discovery.
    fn parts(&self) -> Option<(&Inner, Option<&Client>)> {
        let inner = self.0.as_deref()?;
        Some((inner, inner.client.get()))
    }
}

/// Sends `request` with `http`: the HTTP client of `openidconnect`.
async fn send(
    http: reqwest::Client,
    request: HttpRequest,
    operation: Operation,
) -> Result<HttpResponse, reqwest::Error> {
    let request = request.try_into()?;
    let mut call = Call::new(operation);
    call.start();
    let mut failed = |e: &reqwest::Error| call.end(Outcome::transport(e.is_timeout()));
    let response = http.execute(request).await.inspect_err(&mut failed)?;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.bytes().await.inspect_err(failed)?.to_vec();
    let jwt = headers
        .get("content-type")
        .is_some_and(|v| v == "application/jwt");
    call.end(
        if status.is_success()
            && !jwt
            && serde_json::from_slice::<serde::de::IgnoredAny>(&body).is_err()
        {
            Outcome::Invalid
        } else {
            Outcome::http(status.as_u16())
        },
    );
    let mut out = HttpResponse::new(body);
    *out.status_mut() = status;
    *out.headers_mut() = headers;
    Ok(out)
}

/// What a failed check tells the admin: the two usual mistakes in plain words, else the error.
fn explain(issuer: &url::Url, error: &DiscoveryError<reqwest::Error>) -> String {
    match error {
        DiscoveryError::Response(status, ..) if status.as_u16() == 404 => format!(
            "application not found: {issuer} has no discovery document (HTTP 404); check the \
             application slug in MELODICO_OIDC__ISSUER_URL"
        ),
        DiscoveryError::Request(cause) => format!(
            "cannot reach {}:{}: {}",
            issuer.host_str().unwrap_or_default(),
            issuer.port_or_known_default().unwrap_or_default(),
            chain(cause)
        ),
        _ => chain(error),
    }
}

/// `error` and its causes, for the logs.
fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(e) = cause {
        text.push_str(": ");
        text.push_str(&e.to_string());
        cause = e.source();
    }
    text
}
