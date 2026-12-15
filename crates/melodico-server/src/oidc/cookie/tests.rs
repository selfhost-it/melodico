use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};

use super::{Pending, clear, open, read, seal, set};

const KEY: [u8; 32] = [7; 32];

fn pending() -> Pending {
    Pending {
        state: "state".to_owned(),
        nonce: "nonce".to_owned(),
        pkce_verifier: "verifier".to_owned(),
        remember: true,
        next: "/artists".to_owned(),
        expires_at: 1_600,
    }
}

#[test]
fn a_sealed_sign_in_opens_with_its_key_until_it_expires() {
    let value = seal(&pending(), &KEY);
    assert_eq!(open(&value, &KEY, 1_000), Some(pending()));
    assert_eq!(open(&value, &KEY, 1_600), None, "expired");
    assert_eq!(open(&value, &[8; 32], 1_000), None, "another key");
}

#[test]
fn a_changed_cookie_does_not_open() {
    let value = seal(&pending(), &KEY);
    let (payload, tag) = value.split_once('.').unwrap();
    let mut other = pending();
    other.state = "attacker".to_owned();
    let forged = seal(&other, &[8; 32]);
    let (forged_payload, _) = forged.split_once('.').unwrap();
    for changed in [
        format!("{forged_payload}.{tag}"),
        format!("{payload}."),
        format!("{payload}x.{tag}"),
        payload.to_owned(),
        String::new(),
    ] {
        assert_eq!(open(&changed, &KEY, 1_000), None, "{changed}");
    }
}

#[test]
fn the_cookie_goes_only_to_the_callback() {
    let set = set("v", true).to_str().unwrap().to_owned();
    assert_eq!(
        set,
        "melodico_oidc=v; Max-Age=600; Path=/api/auth/oidc; HttpOnly; SameSite=Lax; Secure"
    );
    let clear = clear(false).to_str().unwrap().to_owned();
    assert_eq!(
        clear,
        "melodico_oidc=; Max-Age=0; Path=/api/auth/oidc; HttpOnly; SameSite=Lax"
    );
    let mut headers = HeaderMap::new();
    headers.insert(
        COOKIE,
        HeaderValue::from_static("melodico_session=s; melodico_oidc=abc.def"),
    );
    assert_eq!(read(&headers), Some("abc.def"));
}
