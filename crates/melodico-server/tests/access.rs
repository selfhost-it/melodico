//! What each route of the API requires of the user: every route of `routes::table`, without a user
//! and for each role, with and without overrides and libraries. A new route joins the matrix
//! as soon as it is in the table.

mod common;

use common::TestApp;
use melodico_core::access::{Libraries, Overrides, Permission, Quality, Rights, Role};
use melodico_core::users;
use melodico_server::auth::Requirement;
use melodico_server::routes::{self, Route};
use serde_json::{Value, json};

const ROLES: [Role; 3] = [Role::Admin, Role::User, Role::Listener];

type Refusal = Option<(u16, String)>;

/// The status and error code of `route` for `client` when the guard refuses it: 401 or 403. None
/// when the request goes on to the handler, whatever it answers.
async fn refusal(app: &TestApp, client: &reqwest::Client, route: &Route) -> Refusal {
    let path = format!("/api{}", route.path.replace("{id}", "0"));
    let response = client
        .request(route.method.clone(), app.url(&path))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    if !matches!(status, 401 | 403) {
        return None;
    }
    let body: Value = response.json().await.unwrap();
    Some((status, body["error"]["code"].as_str().unwrap().to_owned()))
}

/// What `requirement` answers to a user with the defaults of `role` and every library.
fn expected(requirement: Requirement, role: Role) -> Refusal {
    let (code, refused) = match requirement {
        Requirement::Admin | Requirement::AdminIn(_) => ("forbidden", role != Role::Admin),
        Requirement::Permission(p) | Requirement::PermissionIn(p, _) => {
            ("forbidden_permission", !role.defaults().contains(p))
        }
        Requirement::Contributor | Requirement::ContributorIn(_) => {
            ("listener_readonly", role == Role::Listener)
        }
        Requirement::Public | Requirement::SignedIn | Requirement::Library(_) => ("", false),
    };
    refused.then(|| (403, code.to_owned()))
}

/// Runs `UPDATE users SET <column> = <value> WHERE id = <id>`; `column` is one of ours.
async fn update(app: &TestApp, id: i64, column: &str, value: &str) {
    let sql = format!("UPDATE users SET {column} = ? WHERE id = ?");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(value)
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
}

/// A new user with `role`: its id.
async fn user(app: &TestApp, n: &mut u32, role: Role) -> i64 {
    *n += 1;
    app.user(&format!("{}-{n}", role.as_str()), role.as_str())
        .await
        .0
}

#[tokio::test]
async fn every_route_answers_as_its_requirement_says() {
    let app = TestApp::start().await;
    let mut n = 0;
    for route in routes::table() {
        let name = format!("{} {}", route.method, route.path);
        let anonymous = refusal(&app, &app.client, &route).await;
        let expect =
            (route.requirement != Requirement::Public).then(|| (401, "unauthorized".into()));
        assert_eq!(anonymous, expect, "{name} without a user");
        for role in ROLES {
            // A new session for each request: a sign-out ends it.
            let id = user(&app, &mut n, role).await;
            let client = app.session(id, None, None).await;
            let outcome = refusal(&app, &client, &route).await;
            assert_eq!(
                outcome,
                expected(route.requirement, role),
                "{name} {role:?}"
            );
            if let Requirement::Permission(p) | Requirement::PermissionIn(p, _) = route.requirement
            {
                // The override turns the default of the role around, but not for an admin.
                let on = !role.defaults().contains(p);
                update(
                    &app,
                    id,
                    "perm_overrides",
                    &format!(r#"{{"{}": {on}}}"#, p.as_str()),
                )
                .await;
                let client = app.session(id, None, None).await;
                let expect =
                    (role != Role::Admin && !on).then(|| (403, "forbidden_permission".into()));
                let outcome = refusal(&app, &client, &route).await;
                assert_eq!(outcome, expect, "{name} {role:?} override {on}");
            }
            if let Requirement::Library(library)
            | Requirement::AdminIn(library)
            | Requirement::ContributorIn(library)
            | Requirement::PermissionIn(_, library) = route.requirement
            {
                update(&app, id, &format!("lib_{}", library.as_str()), "0").await;
                let client = app.session(id, None, None).await;
                let outcome = refusal(&app, &client, &route).await;
                assert_eq!(
                    outcome,
                    Some((403, "forbidden_library".to_owned())),
                    "{name} {role:?}"
                );
            }
        }
    }
    app.stop().await;
}

#[tokio::test]
async fn a_change_of_role_applies_at_the_next_request() {
    let app = TestApp::start().await;
    let (id, client) = app.user("giulia", "admin").await;
    let sessions = || async {
        let url = app.url(&format!("/api/admin/users/{id}/sessions"));
        client.get(url).send().await.unwrap().status().as_u16()
    };
    assert_eq!(sessions().await, 200);
    update(&app, id, "role", "user").await;
    assert_eq!(sessions().await, 403);
    update(&app, id, "role", "admin").await;
    assert_eq!(sessions().await, 200);
    app.stop().await;
}

#[tokio::test]
async fn new_rights_apply_at_the_next_request() {
    let app = TestApp::start().await;
    let (id, client) = app.user("marco", "user").await;
    let me = || async {
        let response = client.get(app.url("/api/auth/me")).send().await.unwrap();
        response.json::<Value>().await.unwrap()
    };
    let before = me().await;
    assert_eq!(before["role"], "user");
    assert_eq!(
        before["permissions"],
        json!(["download_originals", "share_playlists", "app_access"])
    );
    assert_eq!(before["libraries"], json!(["music", "audiobooks", "radio"]));
    assert_eq!(before["max_quality"], "original");
    let rights = Rights {
        role: Role::Listener,
        overrides: Overrides::from([(Permission::UseAi, true)]),
        libraries: Libraries {
            radio: false,
            ..Libraries::ALL
        },
        max_quality: Quality::Kbps320,
    };
    users::admin::set_rights(&app.db, id, &rights)
        .await
        .unwrap();
    let after = me().await;
    assert_eq!(after["role"], "listener");
    assert_eq!(after["permissions"], json!(["app_access", "use_ai"]));
    assert_eq!(after["libraries"], json!(["music", "audiobooks"]));
    assert_eq!(after["max_quality"], "320");
    app.stop().await;
}
