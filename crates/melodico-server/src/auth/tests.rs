use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn_with_state;
use axum::routing::get;
use axum::{Extension, Router};
use melodico_core::access::{
    Access, Libraries, Library, Overrides, Permission, Quality, Role, effective_permissions,
};
use tower::ServiceExt;

use super::{CurrentUser, Requirement, contribute_in, guard, require, require_in, require_library};

const ROLES: [Role; 3] = [Role::Admin, Role::User, Role::Listener];

fn user(role: Role, overrides: &Overrides, libraries: Libraries) -> CurrentUser {
    CurrentUser {
        user_id: 7,
        access: Access {
            role,
            permissions: effective_permissions(role, overrides),
            libraries,
            max_quality: Quality::Original,
        },
    }
}

/// The status and code of `requirement` for `user`: None when the request goes on.
fn outcome(requirement: Requirement, user: Option<&CurrentUser>) -> Option<(StatusCode, &str)> {
    requirement
        .check(user)
        .err()
        .map(|error| (error.status, error.code))
}

/// The permissions of each role, as docs/permissions.md lists them.
fn by_default(role: Role, permission: Permission) -> bool {
    use Permission::{AppAccess, DownloadOriginals, SharePlaylists};
    match role {
        Role::Admin => true,
        Role::User => matches!(permission, DownloadOriginals | SharePlaylists | AppAccess),
        Role::Listener => permission == AppAccess,
    }
}

const FORBIDDEN_PERMISSION: Option<(StatusCode, &str)> =
    Some((StatusCode::FORBIDDEN, "forbidden_permission"));

#[test]
fn without_a_user_only_public_routes_go_on() {
    let mut all = vec![
        Requirement::SignedIn,
        Requirement::Admin,
        Requirement::Contributor,
    ];
    all.extend(Permission::ALL.map(require));
    all.extend(Library::ALL.map(require_library));
    all.extend(Library::ALL.map(Requirement::AdminIn));
    all.extend(Library::ALL.map(contribute_in));
    for requirement in all {
        assert_eq!(
            outcome(requirement, None),
            Some((StatusCode::UNAUTHORIZED, "unauthorized")),
            "{requirement:?}"
        );
    }
    assert_eq!(outcome(Requirement::Public, None), None);
}

#[test]
fn each_permission_for_each_role_with_and_without_overrides() {
    for role in ROLES {
        for permission in Permission::ALL {
            let requirement = require(permission);
            let plain = user(role, &Overrides::new(), Libraries::ALL);
            let expected = if by_default(role, permission) {
                None
            } else {
                FORBIDDEN_PERMISSION
            };
            assert_eq!(
                outcome(requirement, Some(&plain)),
                expected,
                "{role:?} {permission:?}"
            );
            for on in [true, false] {
                let overridden = user(role, &Overrides::from([(permission, on)]), Libraries::ALL);
                // An admin has every permission, whatever its overrides.
                let allowed = role == Role::Admin || on;
                let expected = if allowed { None } else { FORBIDDEN_PERMISSION };
                assert_eq!(
                    outcome(requirement, Some(&overridden)),
                    expected,
                    "{role:?} {permission:?} override {on}"
                );
            }
        }
    }
}

#[test]
fn each_library_for_each_role() {
    for role in ROLES {
        for library in Library::ALL {
            let requirement = require_library(library);
            let all = user(role, &Overrides::new(), Libraries::ALL);
            assert_eq!(
                outcome(requirement, Some(&all)),
                None,
                "{role:?} {library:?}"
            );
            let admin = (role != Role::Admin).then_some((StatusCode::FORBIDDEN, "forbidden"));
            assert_eq!(outcome(Requirement::AdminIn(library), Some(&all)), admin);
            let mut without = Libraries::ALL;
            match library {
                Library::Music => without.music = false,
                Library::Audiobooks => without.audiobooks = false,
                Library::Radio => without.radio = false,
            }
            // A listener cannot change what it keeps in a library.
            let contributor =
                (role == Role::Listener).then_some((StatusCode::FORBIDDEN, "listener_readonly"));
            assert_eq!(
                outcome(contribute_in(library), Some(&all)),
                contributor,
                "{role:?} contributes in {library:?}"
            );
            let user = user(role, &Overrides::new(), without);
            for requirement in [
                requirement,
                contribute_in(library),
                Requirement::AdminIn(library),
            ] {
                assert_eq!(
                    outcome(requirement, Some(&user)),
                    Some((StatusCode::FORBIDDEN, "forbidden_library")),
                    "{role:?} without {library:?}: {requirement:?}"
                );
            }
        }
    }
}

#[test]
fn a_permission_in_a_library_needs_both() {
    let requirement = require_in(Permission::DownloadOriginals, Library::Music);
    let without_music = Libraries {
        music: false,
        ..Libraries::ALL
    };
    let refused = Overrides::from([(Permission::DownloadOriginals, false)]);
    let forbidden_library = Some((StatusCode::FORBIDDEN, "forbidden_library"));
    for (role, overrides, libraries, expected) in [
        (Role::User, Overrides::new(), Libraries::ALL, None),
        (
            Role::User,
            refused.clone(),
            Libraries::ALL,
            FORBIDDEN_PERMISSION,
        ),
        (
            Role::Listener,
            Overrides::new(),
            Libraries::ALL,
            FORBIDDEN_PERMISSION,
        ),
        (Role::Admin, refused, Libraries::ALL, None),
        // The library comes first.
        (
            Role::Listener,
            Overrides::new(),
            without_music,
            forbidden_library,
        ),
        (
            Role::Admin,
            Overrides::new(),
            without_music,
            forbidden_library,
        ),
    ] {
        let user = user(role, &overrides, libraries);
        assert_eq!(
            outcome(requirement, Some(&user)),
            expected,
            "{role:?} {overrides:?}"
        );
    }
    assert_eq!(
        outcome(requirement, None),
        Some((StatusCode::UNAUTHORIZED, "unauthorized"))
    );
}

#[test]
fn admin_routes_and_contributions_for_each_role() {
    let every = Overrides::from(Permission::ALL.map(|p| (p, true)));
    for role in ROLES {
        for overrides in [Overrides::new(), every.clone()] {
            let user = user(role, &overrides, Libraries::ALL);
            assert_eq!(outcome(Requirement::SignedIn, Some(&user)), None);
            assert_eq!(outcome(Requirement::Public, Some(&user)), None);
            let admin = (role != Role::Admin).then_some((StatusCode::FORBIDDEN, "forbidden"));
            assert_eq!(outcome(Requirement::Admin, Some(&user)), admin, "{role:?}");
            // A listener cannot contribute, whatever its overrides.
            let contributor =
                (role == Role::Listener).then_some((StatusCode::FORBIDDEN, "listener_readonly"));
            assert_eq!(
                outcome(Requirement::Contributor, Some(&user)),
                contributor,
                "{role:?} {overrides:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_user_without_the_radio_gets_403_from_a_radio_route() {
    let radio = Router::new().route(
        "/radio/stations",
        get(|| async { "stations" })
            .route_layer(from_fn_with_state(require_library(Library::Radio), guard)),
    );
    let without = Libraries {
        radio: false,
        ..Libraries::ALL
    };
    for (libraries, status) in [(Libraries::ALL, 200), (without, 403)] {
        let user = user(Role::User, &Overrides::new(), libraries);
        let request = Request::get("/radio/stations").body(Body::empty()).unwrap();
        let response = radio
            .clone()
            .layer(Extension(user))
            .oneshot(request)
            .await
            .unwrap();
        assert_eq!(response.status(), status);
        let body = axum::body::to_bytes(response.into_body(), 1 << 16)
            .await
            .unwrap();
        if status == 403 {
            let error: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(error["error"]["code"], "forbidden_library");
        } else {
            assert_eq!(&body[..], b"stations");
        }
    }
}
