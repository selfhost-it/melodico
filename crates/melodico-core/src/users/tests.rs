use super::{
    NewUser, admin_exists, by_id, create, credentials, delete, set_password_hash, signed_in,
};
use crate::access::{Libraries, Quality, Role};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::sessions::{self, NewSession};

fn user(username: &str) -> NewUser<'_> {
    NewUser {
        username,
        display_name: username,
        role: "user",
        password_hash: Some("hash"),
    }
}

fn unique_violation(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .is_some_and(sqlx::error::DatabaseError::is_unique_violation)
}

async fn session(db: &Db, user_id: i64, id: &str) {
    let session = NewSession {
        user_id,
        remember: false,
        ip: None,
        user_agent: None,
        client_label: None,
        auth_method: "password",
    };
    sessions::create(db, id, session, 1_000).await.unwrap();
}

#[tokio::test]
async fn a_username_is_unique_in_any_case() {
    let (_dir, db) = temp_db().await;
    let id = create(&db, user("Giulia")).await.unwrap();
    for taken in ["giulia", "GIULIA", "Giulia"] {
        let error = create(&db, user(taken)).await.unwrap_err();
        assert!(unique_violation(&error), "{taken}: {error}");
    }
    let found = credentials(&db, "gIuLiA").await.unwrap().unwrap();
    assert_eq!(found.user_id, id);
    assert_eq!(found.password_hash.as_deref(), Some("hash"));
    assert!(credentials(&db, "marco").await.unwrap().is_none());
}

#[tokio::test]
async fn a_user_has_a_known_role_and_quality() {
    let (_dir, db) = temp_db().await;
    let error = create(
        &db,
        NewUser {
            role: "owner",
            ..user("giulia")
        },
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("CHECK"), "{error}");
    let id = create(&db, user("giulia")).await.unwrap();
    let quality = sqlx::query!("UPDATE users SET max_quality = '256' WHERE id = ?", id)
        .execute(db.write())
        .await
        .unwrap_err();
    assert!(quality.to_string().contains("CHECK"), "{quality}");
    let found = by_id(&db, id).await.unwrap().unwrap();
    // The defaults: the role's permissions, every library, the original quality.
    assert_eq!(found.access.role, Role::User);
    assert_eq!(found.access.permissions, Role::User.defaults());
    assert_eq!(found.access.libraries, Libraries::ALL);
    assert_eq!(found.access.max_quality, Quality::Original);
    assert!(!found.disabled);
}

#[tokio::test]
async fn an_oidc_identity_belongs_to_one_user() {
    let (_dir, db) = temp_db().await;
    for name in ["giulia", "marco"] {
        create(
            &db,
            NewUser {
                password_hash: None,
                ..user(name)
            },
        )
        .await
        .unwrap();
    }
    let link = |name: &'static str, subject: &'static str| {
        let db = db.clone();
        async move {
            sqlx::query!(
                "UPDATE users SET oidc_issuer = 'https://auth.example', oidc_subject = ?
                 WHERE username = ?",
                subject,
                name
            )
            .execute(db.write())
            .await
        }
    };
    link("giulia", "abc").await.unwrap();
    let error = link("marco", "abc").await.unwrap_err();
    assert!(unique_violation(&error), "{error}");
    link("marco", "def").await.unwrap();
}

#[tokio::test]
async fn deleting_a_user_deletes_its_sessions() {
    let (_dir, db) = temp_db().await;
    let giulia = create(&db, user("giulia")).await.unwrap();
    let marco = create(&db, user("marco")).await.unwrap();
    session(&db, giulia, "a").await;
    session(&db, giulia, "b").await;
    session(&db, marco, "c").await;
    assert!(delete(&db, giulia).await.unwrap());
    assert!(!delete(&db, giulia).await.unwrap());
    let left = sqlx::query_scalar!("SELECT id FROM sessions")
        .fetch_all(db.read())
        .await
        .unwrap();
    assert_eq!(left, ["c"]);
    assert!(by_id(&db, giulia).await.unwrap().is_none());
}

#[tokio::test]
async fn a_sign_in_and_a_new_hash_are_saved() {
    let (_dir, db) = temp_db().await;
    let id = create(&db, user("giulia")).await.unwrap();
    set_password_hash(&db, id, "new").await.unwrap();
    signed_in(&db, id, 1_234).await.unwrap();
    let row = sqlx::query!("SELECT password_hash, last_login_at, last_seen_at FROM users")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(row.password_hash.as_deref(), Some("new"));
    assert_eq!(
        (row.last_login_at, row.last_seen_at),
        (Some(1_234), Some(1_234))
    );
}

#[tokio::test]
async fn an_admin_exists_once_an_enabled_user_has_the_role() {
    let (_dir, db) = temp_db().await;
    assert!(!admin_exists(&db).await.unwrap());
    create(&db, user("giulia")).await.unwrap();
    assert!(!admin_exists(&db).await.unwrap());
    let admin = create(
        &db,
        NewUser {
            role: "admin",
            ..user("marco")
        },
    )
    .await
    .unwrap();
    assert!(admin_exists(&db).await.unwrap());
    sqlx::query!("UPDATE users SET disabled = 1 WHERE id = ?", admin)
        .execute(db.write())
        .await
        .unwrap();
    assert!(!admin_exists(&db).await.unwrap());
}
