use axum::http::header::COOKIE;
use axum::http::{HeaderMap, HeaderValue};
use tokio_util::sync::CancellationToken;

use super::{Signouts, clear_cookie, set_cookie, token};

fn headers(cookies: &[&'static str]) -> HeaderMap {
    let mut headers = HeaderMap::new();
    for cookie in cookies {
        headers.append(COOKIE, HeaderValue::from_static(cookie));
    }
    headers
}

#[test]
fn the_token_comes_from_the_session_cookie_only() {
    assert_eq!(token(&headers(&[])), None);
    assert_eq!(token(&headers(&["theme=dark"])), None);
    assert_eq!(token(&headers(&["melodico_session=abc"])), Some("abc"));
    assert_eq!(
        token(&headers(&["theme=dark; melodico_session=abc; lang=it"])),
        Some("abc")
    );
    assert_eq!(
        token(&headers(&["theme=dark", "melodico_session=abc"])),
        Some("abc")
    );
    assert_eq!(token(&headers(&["xmelodico_session=abc"])), None);
}

#[test]
fn the_cookie_is_http_only_lax_and_secure_with_https() {
    assert_eq!(
        set_cookie("abc", false, false),
        "melodico_session=abc; Path=/; HttpOnly; SameSite=Lax"
    );
    assert_eq!(
        set_cookie("abc", true, true),
        "melodico_session=abc; Max-Age=7776000; Path=/; HttpOnly; SameSite=Lax; Secure"
    );
    assert_eq!(
        clear_cookie(false),
        "melodico_session=; Max-Age=0; Path=/; HttpOnly; SameSite=Lax"
    );
}

#[test]
fn a_sign_out_cancels_the_token_of_its_user_only() {
    let stopping = CancellationToken::new();
    let signouts = Signouts::new(stopping.clone());
    let (first, second) = (signouts.token(1), signouts.token(2));
    signouts.sign_out(1);
    assert!(first.is_cancelled());
    assert!(!second.is_cancelled());
    assert!(
        !signouts.token(1).is_cancelled(),
        "a new token after the sign-out"
    );
    stopping.cancel();
    assert!(second.is_cancelled(), "every token ends at shutdown");
}
