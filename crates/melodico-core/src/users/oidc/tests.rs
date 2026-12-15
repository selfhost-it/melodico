use super::{Identity, SignIn, sign_in};
use crate::access::Role;
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::users;

const ISSUER: &str = "https://auth.example.org/application/o/melodico/";

fn mario() -> Identity<'static> {
    Identity {
        issuer: ISSUER,
        subject: "sub-mario",
        display_name: Some("Mario Rossi"),
        email: Some("mario@example.org"),
        email_verified: true,
    }
}

/// An account that an admin created, with a password, `role` and `email`: its id.
async fn account(db: &Db, username: &str, role: &str, email: Option<&str>) -> i64 {
    sqlx::query_scalar(
        "INSERT INTO users (username, display_name, email, role, password_hash)
         VALUES (?1, ?1, ?2, ?3, 'hash') RETURNING id",
    )
    .bind(username)
    .bind(email)
    .bind(role)
    .fetch_one(db.write())
    .await
    .unwrap()
}

async fn user_count(db: &Db) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM users")
        .fetch_one(db.read())
        .await
        .unwrap()
}

fn refused(outcome: SignIn) -> bool {
    matches!(outcome, SignIn::NoAccount(_))
}

#[tokio::test]
async fn the_first_sign_in_links_the_account_of_the_verified_email() {
    let (_dir, db) = temp_db().await;
    let id = account(&db, "mario", "listener", Some("Mario@Example.ORG")).await;
    assert_eq!(sign_in(&db, mario()).await.unwrap(), SignIn::Allowed(id));
    assert_eq!(user_count(&db).await, 1, "no user created");
    let account = users::account(&db, id).await.unwrap().unwrap();
    assert!(account.oidc);
    assert_eq!(
        account.password_hash.as_deref(),
        Some("hash"),
        "the password stays"
    );
    let user = users::by_id(&db, id).await.unwrap().unwrap();
    assert_eq!(user.username, "mario");
    assert_eq!(user.display_name, "Mario Rossi");
    assert_eq!(user.email.as_deref(), Some("mario@example.org"));
    assert_eq!(user.access.role, Role::Listener, "the role stays");
}

#[tokio::test]
async fn a_linked_subject_signs_in_to_its_user_whatever_its_email() {
    let (_dir, db) = temp_db().await;
    let id = account(&db, "mario", "admin", Some("mario@example.org")).await;
    sign_in(&db, mario()).await.unwrap();
    let changed = Identity {
        display_name: None,
        email: Some("rossi@example.org"),
        email_verified: false,
        ..mario()
    };
    assert_eq!(sign_in(&db, changed).await.unwrap(), SignIn::Allowed(id));
    let user = users::by_id(&db, id).await.unwrap().unwrap();
    assert_eq!(user.display_name, "Mario Rossi");
    assert_eq!(user.email.as_deref(), Some("rossi@example.org"));
    assert_eq!(user.access.role, Role::Admin, "the role stays");
    let no_email = Identity {
        email: None,
        ..mario()
    };
    assert_eq!(sign_in(&db, no_email).await.unwrap(), SignIn::Allowed(id));
    let user = users::by_id(&db, id).await.unwrap().unwrap();
    assert_eq!(
        user.email.as_deref(),
        Some("rossi@example.org"),
        "the email stays"
    );
}

#[tokio::test]
async fn without_a_single_free_account_of_a_verified_email_nobody_signs_in() {
    let (_dir, db) = temp_db().await;
    // No account.
    assert!(refused(sign_in(&db, mario()).await.unwrap()));
    account(&db, "mario", "user", Some("mario@example.org")).await;
    let unverified = Identity {
        email_verified: false,
        ..mario()
    };
    assert!(refused(sign_in(&db, unverified).await.unwrap()));
    let no_email = Identity {
        email: None,
        ..mario()
    };
    assert!(refused(sign_in(&db, no_email).await.unwrap()));
    // The account is linked to another subject.
    let other = Identity {
        subject: "sub-other",
        ..mario()
    };
    assert!(matches!(
        sign_in(&db, other).await.unwrap(),
        SignIn::Allowed(_)
    ));
    assert!(refused(sign_in(&db, mario()).await.unwrap()));
    // Two accounts without a link have the email.
    let (_dir, db) = temp_db().await;
    account(&db, "mario", "user", Some("mario@example.org")).await;
    account(&db, "mario2", "user", Some("MARIO@example.org")).await;
    assert!(refused(sign_in(&db, mario()).await.unwrap()));
    let linked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM users WHERE oidc_subject IS NOT NULL")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(linked, 0);
    assert_eq!(user_count(&db).await, 2, "no user created");
}

#[tokio::test]
async fn two_first_sign_ins_at_once_link_once() {
    let (_dir, db) = temp_db().await;
    let id = account(&db, "mario", "user", Some("mario@example.org")).await;
    let (a, b) = tokio::join!(sign_in(&db, mario()), sign_in(&db, mario()));
    assert_eq!(a.unwrap(), SignIn::Allowed(id));
    assert_eq!(b.unwrap(), SignIn::Allowed(id));
    let (_dir, db) = temp_db().await;
    let id = account(&db, "mario", "user", Some("mario@example.org")).await;
    let other = Identity {
        subject: "sub-other",
        ..mario()
    };
    let (a, b) = tokio::join!(sign_in(&db, mario()), sign_in(&db, other));
    let outcomes = [a.unwrap(), b.unwrap()];
    assert_eq!(outcomes.iter().filter(|o| refused(**o)).count(), 1);
    assert!(outcomes.contains(&SignIn::Allowed(id)));
}

#[tokio::test]
async fn a_disabled_user_does_not_sign_in() {
    let (_dir, db) = temp_db().await;
    let id = account(&db, "mario", "user", Some("mario@example.org")).await;
    sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(sign_in(&db, mario()).await.unwrap(), SignIn::Disabled(id));
    let account = users::account(&db, id).await.unwrap().unwrap();
    assert!(!account.oidc, "a disabled account is not linked");
    let user = users::by_id(&db, id).await.unwrap().unwrap();
    assert_eq!(user.display_name, "mario", "nor changed");
    sqlx::query("UPDATE users SET disabled = 0 WHERE id = ?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(sign_in(&db, mario()).await.unwrap(), SignIn::Allowed(id));
    sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
        .bind(id)
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(sign_in(&db, mario()).await.unwrap(), SignIn::Disabled(id));
}
