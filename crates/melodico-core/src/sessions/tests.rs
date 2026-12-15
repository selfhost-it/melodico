use super::{
    IDLE_FOR, NewSession, REMEMBER_FOR, active, create, id_of, list, new_token, revoke, revoke_all,
    revoke_others, touch,
};
use crate::access::{Library, Permission, Quality, Role};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::users::{self, NewUser};

const NOW: i64 = 1_800_000_000;

async fn user(db: &Db, username: &str, role: &str) -> i64 {
    let user = NewUser {
        username,
        display_name: username,
        role,
        password_hash: None,
    };
    users::create(db, user).await.unwrap()
}

fn new(user_id: i64, remember: bool) -> NewSession<'static> {
    NewSession {
        user_id,
        remember,
        ip: Some("192.0.2.1"),
        user_agent: Some("Firefox"),
        client_label: None,
        auth_method: "password",
    }
}

async fn expires_at(db: &Db, id: &str) -> i64 {
    sqlx::query_scalar!("SELECT expires_at FROM sessions WHERE id = ?", id)
        .fetch_one(db.read())
        .await
        .unwrap()
}

#[test]
fn a_token_is_32_random_bytes_and_only_its_hash_is_the_id() {
    let (token, id) = new_token();
    assert_eq!(token.len(), 43, "{token}");
    assert!(
        token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    );
    assert_eq!(id, id_of(&token));
    assert_eq!(id.len(), 64);
    assert_ne!(id, token);
    assert_ne!(new_token().0, token);
}

#[tokio::test]
async fn a_session_is_active_until_it_expires() {
    let (_dir, db) = temp_db().await;
    let admin = user(&db, "giulia", "admin").await;
    create(&db, "a", new(admin, false), NOW).await.unwrap();
    create(&db, "b", new(admin, true), NOW).await.unwrap();
    assert_eq!(expires_at(&db, "a").await, NOW + IDLE_FOR);
    assert_eq!(expires_at(&db, "b").await, NOW + REMEMBER_FOR);
    let found = active(&db, "a", NOW + 10).await.unwrap().unwrap();
    assert_eq!(
        (found.user_id, found.access.role, found.remember),
        (admin, Role::Admin, false)
    );
    assert_eq!(found.last_seen_at, NOW);
    assert!(active(&db, "a", NOW + IDLE_FOR).await.unwrap().is_none());
    assert!(active(&db, "b", NOW + IDLE_FOR).await.unwrap().is_some());
    assert!(active(&db, "missing", NOW).await.unwrap().is_none());
}

#[tokio::test]
async fn a_use_slides_the_expiry() {
    let (_dir, db) = temp_db().await;
    let id = user(&db, "giulia", "user").await;
    create(&db, "a", new(id, false), NOW).await.unwrap();
    touch(&db, "a", id, false, NOW + 3_600).await.unwrap();
    assert_eq!(expires_at(&db, "a").await, NOW + 3_600 + IDLE_FOR);
    let found = active(&db, "a", NOW + IDLE_FOR + 1).await.unwrap().unwrap();
    assert_eq!(found.last_seen_at, NOW + 3_600);
    assert_eq!(found.access.role, Role::User);
    let seen = sqlx::query_scalar!("SELECT last_seen_at FROM users WHERE id = ?", id)
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(seen, Some(NOW + 3_600));
}

#[tokio::test]
async fn a_disabled_user_has_no_active_session() {
    let (_dir, db) = temp_db().await;
    let id = user(&db, "giulia", "user").await;
    create(&db, "a", new(id, true), NOW).await.unwrap();
    sqlx::query!("UPDATE users SET disabled = 1 WHERE id = ?", id)
        .execute(db.write())
        .await
        .unwrap();
    assert!(active(&db, "a", NOW).await.unwrap().is_none());
}

#[tokio::test]
async fn the_devices_of_a_user_are_its_live_sessions() {
    let (_dir, db) = temp_db().await;
    let giulia = user(&db, "giulia", "user").await;
    let marco = user(&db, "marco", "user").await;
    create(&db, "old", new(giulia, false), NOW - IDLE_FOR - 1)
        .await
        .unwrap();
    create(&db, "a", new(giulia, false), NOW).await.unwrap();
    create(&db, "b", new(giulia, true), NOW + 5).await.unwrap();
    create(&db, "m", new(marco, true), NOW).await.unwrap();
    let ids = |devices: Vec<super::Device>| devices.into_iter().map(|d| d.id).collect::<Vec<_>>();
    assert_eq!(ids(list(&db, giulia, NOW + 5).await.unwrap()), ["b", "a"]);
    let device = list(&db, marco, NOW).await.unwrap().remove(0);
    assert_eq!(device.ip.as_deref(), Some("192.0.2.1"));
    assert_eq!(device.user_agent.as_deref(), Some("Firefox"));
    assert_eq!(device.auth_method, "password");
    // A new session cleared the expired one.
    let count = sqlx::query_scalar!("SELECT count(*) FROM sessions WHERE id = 'old'")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn a_user_revokes_only_its_own_sessions() {
    let (_dir, db) = temp_db().await;
    let giulia = user(&db, "giulia", "user").await;
    let marco = user(&db, "marco", "user").await;
    for id in ["a", "b", "c"] {
        create(&db, id, new(giulia, false), NOW).await.unwrap();
    }
    create(&db, "m", new(marco, false), NOW).await.unwrap();
    assert!(!revoke(&db, giulia, "m").await.unwrap());
    assert!(revoke(&db, giulia, "a").await.unwrap());
    assert_eq!(revoke_others(&db, giulia, "b").await.unwrap(), 1);
    assert!(active(&db, "b", NOW).await.unwrap().is_some());
    assert!(active(&db, "c", NOW).await.unwrap().is_none());
    assert_eq!(revoke_all(&db, giulia).await.unwrap(), 1);
    assert!(active(&db, "m", NOW).await.unwrap().is_some());
}

#[tokio::test]
async fn a_session_reads_the_access_of_its_user_as_it_is_now() {
    let (_dir, db) = temp_db().await;
    let id = user(&db, "giulia", "user").await;
    create(&db, "a", new(id, false), NOW).await.unwrap();
    let before = active(&db, "a", NOW).await.unwrap().unwrap().access;
    assert!(!before.permissions.contains(Permission::UseAi));
    assert!(before.libraries.contains(Library::Radio));
    sqlx::query!(
        r#"UPDATE users SET role = 'listener', perm_overrides = '{"use_ai": true}', lib_radio = 0,
                             max_quality = '128'
           WHERE id = ?"#,
        id
    )
    .execute(db.write())
    .await
    .unwrap();
    let after = active(&db, "a", NOW).await.unwrap().unwrap().access;
    assert_eq!(after.role, Role::Listener);
    assert!(after.permissions.contains(Permission::UseAi));
    assert!(!after.libraries.contains(Library::Radio));
    assert_eq!(after.max_quality, Quality::Kbps128);
    sqlx::query!(
        r#"UPDATE users SET perm_overrides = '{"fly": true}' WHERE id = ?"#,
        id
    )
    .execute(db.write())
    .await
    .unwrap();
    assert!(active(&db, "a", NOW).await.is_err());
}
