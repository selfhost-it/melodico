use super::loggable;

#[test]
fn the_token_of_a_link_stays_out_of_the_logs() {
    for (path, logged) in [
        ("/api/password-reset/secret", "/api/password-reset/{token}"),
        ("/reset-password/secret", "/reset-password/{token}"),
    ] {
        assert_eq!(loggable(path), logged);
    }
}

#[test]
fn other_paths_are_logged_as_they_are() {
    for path in [
        "/api/admin/users/3/password-reset",
        "/api/password-reset",
        "/healthz",
    ] {
        assert_eq!(loggable(path), path);
    }
}
