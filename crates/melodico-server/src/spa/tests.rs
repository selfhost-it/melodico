use super::{csp, inline_scripts};
use crate::security::CSP;

#[test]
fn only_inline_scripts_count() {
    let html = r#"<head><script type="module" src="/_app/a.js"></script>
        <script>one()</script></head><body><script >
two()
</script></body>"#;
    assert_eq!(inline_scripts(html), ["one()", "\ntwo()\n"]);
    let none: Vec<&str> = Vec::new();
    assert_eq!(inline_scripts("<p>no scripts</p>"), none);
    assert_eq!(inline_scripts("<script>never closed"), none);
}

#[test]
fn the_csp_allows_the_inline_scripts_by_their_hash() {
    // echo -n 'alert(1)' | openssl dgst -sha256 -binary | base64
    let policy = csp("<script>alert(1)</script>");
    assert_eq!(
        policy,
        format!("{CSP}; script-src 'self' 'sha256-bhHHL3z2vDgxUt0W3dWQOrprscmda2Y5pLsLg4GF+pI='")
    );
    assert_eq!(csp(""), format!("{CSP}; script-src 'self'"));
}
