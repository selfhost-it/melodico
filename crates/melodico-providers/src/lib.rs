//! External service clients of melodico: Deezer, Open Library, radio-browser and AI providers.

pub mod ai;
pub mod deezer;
mod files;
mod limit;
pub mod lrclib;
pub mod openlibrary;
pub mod radio_browser;
mod switch;

/// Installs ring as the rustls crypto provider of the process, if none is installed. reqwest needs
/// one before it builds any client, even one that only speaks plain HTTP: call it before
/// `reqwest::Client::builder()`.
pub fn install_crypto_provider() {
    // ring has no post-quantum key exchange, but aws-lc-rs, the provider reqwest offers, has a
    // license that cargo deny refuses.
    #[expect(
        deprecated,
        reason = "ring is the provider with a license that suits AGPL"
    )]
    let provider = rustls::crypto::ring::default_provider();
    // Err: a provider is installed already.
    let _ = provider.install_default();
}

/// Inspect request failures while reqwest still distinguishes timeout from transport errors.
fn network(call: &mut melodico_core::metrics::providers::Call, error: &reqwest::Error) {
    call.end(melodico_core::metrics::providers::Outcome::transport(
        error.is_timeout(),
    ));
}
