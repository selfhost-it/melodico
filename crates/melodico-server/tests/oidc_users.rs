//! Users of OIDC through the whole sign-in: the account that an admin created is linked at the first
//! sign-in and keeps its role and its password; nobody else gets in, and no account is created; a
//! disabled user stays out, and its account is not linked; an admin sets the email of an account without one. The rules themselves are tested in `melodico_core::users::oidc`.

mod common;

use common::TestApp;
use common::idp::{Idp, Person, Quirk, account, browser, finish, to_callback};
use melodico_core::password;
use serde_json::{Value, json};

const PASSWORD: &str = "correct horse battery";
const NO_ACCOUNT: &str = "/login?oidc_error=oidc_no_account";

/// Signs `person` in at `app`: where melodico sends the browser, and the profile when signed in.
async fn sign_in(app: &TestApp, idp: &Idp, person: Person) -> (String, Option<Value>) {
    idp.sign_in_as(person);
    let browser = browser();
    let callback = to_callback(&browser, &app.url("/api/auth/oidc/start")).await;
    let landing = finish(&browser, callback).await;
    let me = browser.get(app.url("/api/auth/me")).send().await.unwrap();
    let profile = if me.status() == 200 {
        Some(me.json().await.unwrap())
    } else {
        None
    };
    (landing, profile)
}

async fn user_count(app: &TestApp) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(app.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn the_account_of_the_admin_is_linked_and_keeps_its_role_and_password() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let hash = password::hash(PASSWORD);
    let id = account(&app.db, "mario", "listener", Some(&hash)).await;
    let (landing, profile) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, "/");
    let profile = profile.unwrap();
    assert_eq!(profile["id"], id);
    assert_eq!(
        profile["role"], "listener",
        "the groups of the provider do not count"
    );
    assert_eq!(profile["oidc"], true);
    assert_eq!(profile["local_password"], true);
    let (_, again) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(again.unwrap()["id"], id);
    let login = app
        .client
        .post(app.url("/api/auth/login"))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "username": "mario", "password": PASSWORD, "remember": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 200, "the password still signs in");
    assert_eq!(user_count(&app).await, 1);
    app.stop().await;
}

#[tokio::test]
async fn without_an_account_of_a_verified_email_nobody_gets_in() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (landing, profile) = sign_in(&app, &idp, Person::new("anna")).await;
    assert_eq!(landing, NO_ACCOUNT);
    assert!(profile.is_none());
    account(&app.db, "mario", "user", None).await;
    let unverified = Person {
        email_verified: false,
        ..Person::new("mario")
    };
    let (landing, profile) = sign_in(&app, &idp, unverified).await;
    assert_eq!(landing, NO_ACCOUNT);
    assert!(profile.is_none());
    assert_eq!(user_count(&app).await, 1, "no account created");
    app.stop().await;
}

#[tokio::test]
async fn a_disabled_user_stays_out() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let id = account(&app.db, "mario", "user", None).await;
    sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (landing, profile) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, "/login?oidc_error=account_disabled");
    assert!(profile.is_none());
    let (subject, name): (Option<String>, String) =
        sqlx::query_as("SELECT oidc_subject, display_name FROM users WHERE id = ?")
            .bind(id)
            .fetch_one(app.db.read())
            .await
            .unwrap();
    assert_eq!(subject, None, "the refused sign-in links nothing");
    assert_eq!(name, "mario", "and changes nothing");
    sqlx::query("UPDATE users SET disabled = 0 WHERE id = ?")
        .bind(id)
        .execute(app.db.write())
        .await
        .unwrap();
    let (landing, profile) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, "/", "enabled again, the account links");
    assert_eq!(profile.unwrap()["id"], id);
    app.stop().await;
}

#[tokio::test]
async fn a_failing_userinfo_leaves_the_id_token_to_decide() {
    let idp = Idp::start().await;
    idp.set_quirk(Quirk::UserinfoFails);
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let id = account(&app.db, "mario", "user", None).await;
    // No name in the ID token: melodico asks userinfo, which fails.
    let nameless = Person {
        name: None,
        ..Person::new("mario")
    };
    let (landing, profile) = sign_in(&app, &idp, nameless.clone()).await;
    assert_eq!(landing, "/", "the ID token has the verified email");
    let profile = profile.unwrap();
    assert_eq!(profile["id"], id);
    assert_eq!(profile["display_name"], "mario", "the name stays");
    // No email either: the linked subject is enough.
    let bare = Person {
        email: None,
        ..nameless
    };
    let (landing, profile) = sign_in(&app, &idp, bare).await;
    assert_eq!(landing, "/");
    assert_eq!(profile.unwrap()["id"], id);
    // Without a link the rules refuse it, as without userinfo.
    account(&app.db, "anna", "user", None).await;
    let anna = Person {
        email: None,
        ..Person::new("anna")
    };
    assert_eq!(sign_in(&app, &idp, anna).await.0, NO_ACCOUNT);
    app.stop().await;
}

#[tokio::test]
async fn a_sign_in_without_an_email_keeps_the_saved_one() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let id = account(&app.db, "mario", "user", None).await;
    let (landing, _) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, "/");
    let no_email = Person {
        email: None,
        ..Person::new("mario")
    };
    let (landing, profile) = sign_in(&app, &idp, no_email).await;
    assert_eq!(landing, "/");
    let profile = profile.unwrap();
    assert_eq!(profile["id"], id);
    assert_eq!(profile["email"], "mario@example.org");
    app.stop().await;
}

/// `PUT /api/admin/users/{id}/email` from `admin`: the status and the error code.
async fn set_email(app: &TestApp, admin: &reqwest::Client, id: i64, email: Value) -> (u16, Value) {
    let response = admin
        .put(app.url(&format!("/api/admin/users/{id}/email")))
        .header("sec-fetch-site", "same-origin")
        .json(&json!({ "email": email }))
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    (status, body["error"]["code"].clone())
}

#[tokio::test]
async fn an_admin_sets_the_email_that_links_an_account_without_one() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (_, admin) = app.user("giulia", "admin").await;
    // Created without an email.
    let (mario, _) = app.user("mario", "user").await;
    let (landing, _) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, NO_ACCOUNT);

    for bad in ["mario", "a@b@c", "mario @example.org"] {
        assert_eq!(
            set_email(&app, &admin, mario, json!(bad)).await,
            (422, json!("invalid_request")),
            "{bad}"
        );
    }
    let unknown = set_email(&app, &admin, mario + 100, json!("x@example.org")).await;
    assert_eq!(unknown, (404, json!("not_found")));
    let set = set_email(&app, &admin, mario, json!(" mario@example.org ")).await;
    assert_eq!(set.0, 204);

    let (landing, profile) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(landing, "/");
    assert_eq!(profile.unwrap()["id"], mario);
    let linked = set_email(&app, &admin, mario, json!("other@example.org")).await;
    assert_eq!(
        linked,
        (403, json!("managed_by_oidc")),
        "the provider sets the email of a linked account"
    );
    assert_eq!(user_count(&app).await, 2);
    app.stop().await;
}

async fn unlink(app: &TestApp, client: &reqwest::Client, id: i64) -> (u16, Value) {
    let response = client
        .delete(app.url(&format!("/api/admin/users/{id}/oidc")))
        .header("sec-fetch-site", "same-origin")
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    (status, body["error"]["code"].clone())
}

async fn listed(app: &TestApp, admin: &reqwest::Client, id: i64) -> Value {
    let list: Value = admin
        .get(app.url("/api/admin/users"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    list["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == id)
        .unwrap()
        .clone()
}

#[tokio::test]
async fn unlink_keeps_sessions_and_allows_a_new_link_by_verified_email() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (_, admin) = app.user("giulia", "admin").await;
    let hash = password::hash(PASSWORD);
    let id = account(&app.db, "mario", "user", Some(&hash)).await;
    let session = app.session(id, None, None).await;
    assert_eq!(sign_in(&app, &idp, Person::new("mario")).await.0, "/");
    let linked = listed(&app, &admin, id).await;
    assert_eq!(linked["oidc"], true);
    assert!(linked["oidc_linked_at"].as_i64().unwrap() >= linked["created_at"].as_i64().unwrap());
    assert_eq!(unlink(&app, &session, id).await.0, 403);
    assert_eq!(unlink(&app, &admin, id).await.0, 204);
    let unlinked = listed(&app, &admin, id).await;
    assert_eq!(unlinked["oidc"], false);
    assert_eq!(unlinked.get("oidc_linked_at"), Some(&Value::Null));
    assert_eq!(unlink(&app, &admin, id).await.0, 204);
    assert_eq!(
        session
            .get(app.url("/api/auth/me"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let (_, profile) = sign_in(&app, &idp, Person::new("mario")).await;
    assert_eq!(profile.unwrap()["id"], id);
    assert_eq!(listed(&app, &admin, id).await["oidc"], true);
    app.stop().await;
}

#[tokio::test]
async fn unlink_requires_an_existing_user_with_a_password() {
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (_, admin) = app.user("giulia", "admin").await;
    let id = account(&app.db, "mario", "user", None).await;
    assert_eq!(sign_in(&app, &idp, Person::new("mario")).await.0, "/");
    assert_eq!(
        unlink(&app, &admin, id).await,
        (409, json!("no_local_password"))
    );
    assert_eq!(listed(&app, &admin, id).await["oidc"], true);
    assert_eq!(
        unlink(&app, &admin, id + 1).await,
        (404, json!("not_found"))
    );
    app.stop().await;
}

#[tokio::test]
async fn only_an_actual_unlink_logs_the_removed_identity() {
    let log = tempfile::NamedTempFile::new().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .json()
        .with_writer(std::sync::Mutex::new(log.reopen().unwrap()))
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let idp = Idp::start().await;
    let app = TestApp::start_oidc(idp.oidc().await).await;
    let (admin_id, admin) = app.user("giulia", "admin").await;
    let hash = password::hash(PASSWORD);
    let id = account(&app.db, "mario", "user", Some(&hash)).await;

    assert_eq!(unlink(&app, &admin, id).await.0, 204);
    assert_eq!(sign_in(&app, &idp, Person::new("mario")).await.0, "/");
    assert_eq!(unlink(&app, &admin, id).await.0, 204);
    assert_eq!(unlink(&app, &admin, id).await.0, 204);
    app.stop().await;

    let entries: Vec<Value> = std::fs::read_to_string(log.path())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["fields"].take())
        .filter(|fields| fields["message"] == "OIDC identity unlinked")
        .collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["user"], id);
    assert_eq!(entries[0]["admin"], admin_id);
    assert_eq!(entries[0]["issuer"], idp.issuer);
    assert_eq!(entries[0]["subject"], "sub-mario");
}
