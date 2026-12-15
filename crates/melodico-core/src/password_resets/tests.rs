use super::{VALID_FOR, complete, create, usable};
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::links::Unusable;
use crate::sessions::{self, NewSession};
use crate::users::{self, NewUser};

const NOW: i64 = 1_000_000;

/// `marco` with a password and two sessions: his id.
async fn marco(db: &Db) -> i64 {
    let user = NewUser {
        username: "marco",
        display_name: "Marco",
        role: "user",
        password_hash: Some("old"),
    };
    let id = users::create(db, user).await.unwrap();
    for session in ["a", "b"] {
        let new = NewSession {
            user_id: id,
            remember: true,
            ip: None,
            user_agent: None,
            client_label: None,
            auth_method: "password",
        };
        sessions::create(db, session, new, NOW).await.unwrap();
    }
    id
}

async fn hash_of(db: &Db, id: i64) -> Option<String> {
    users::account(db, id).await.unwrap().unwrap().password_hash
}

#[tokio::test]
async fn a_link_sets_the_password_once_and_ends_every_session() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    let (token, expires_at) = create(&db, id, NOW).await.unwrap();
    assert_eq!(expires_at, NOW + VALID_FOR);
    let reset = usable(&db, &token, NOW + 1).await.unwrap().unwrap();
    assert_eq!((reset.user_id, reset.username.as_str()), (id, "marco"));
    assert!(!reset.oidc_only);

    assert_eq!(
        complete(&db, &token, "new", NOW + 2).await.unwrap(),
        Ok((id, 2))
    );
    assert_eq!(hash_of(&db, id).await.as_deref(), Some("new"));
    assert_eq!(sessions::list(&db, id, NOW + 2).await.unwrap(), []);

    assert_eq!(
        usable(&db, &token, NOW + 3).await.unwrap(),
        Err(Unusable::Used)
    );
    assert_eq!(
        complete(&db, &token, "again", NOW + 3).await.unwrap(),
        Err(Unusable::Used)
    );
    assert_eq!(hash_of(&db, id).await.as_deref(), Some("new"));
}

#[tokio::test]
async fn a_link_expires_after_24_hours() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    let (token, end) = create(&db, id, NOW).await.unwrap();
    assert!(usable(&db, &token, end - 1).await.unwrap().is_ok());
    assert_eq!(
        usable(&db, &token, end).await.unwrap(),
        Err(Unusable::Expired)
    );
    assert_eq!(
        complete(&db, &token, "new", end).await.unwrap(),
        Err(Unusable::Expired)
    );
    assert_eq!(hash_of(&db, id).await.as_deref(), Some("old"));
    assert_eq!(sessions::list(&db, id, NOW).await.unwrap().len(), 2);
}

#[tokio::test]
async fn a_new_link_replaces_the_old_one() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    let (old, _) = create(&db, id, NOW).await.unwrap();
    let (new, _) = create(&db, id, NOW + 1).await.unwrap();
    assert_eq!(
        usable(&db, &old, NOW + 2).await.unwrap(),
        Err(Unusable::NotFound)
    );
    assert!(usable(&db, &new, NOW + 2).await.unwrap().is_ok());
    assert_eq!(
        usable(&db, "nope", NOW).await.unwrap(),
        Err(Unusable::NotFound)
    );
}

#[tokio::test]
async fn a_user_of_oidc_only_is_marked() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    sqlx::query(
        "UPDATE users SET oidc_issuer = 'https://sso', oidc_subject = 's', password_hash = NULL",
    )
    .execute(db.write())
    .await
    .unwrap();
    let (token, _) = create(&db, id, NOW).await.unwrap();
    assert!(usable(&db, &token, NOW).await.unwrap().unwrap().oidc_only);
}

#[tokio::test]
async fn deleting_the_user_deletes_the_link() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    let (token, _) = create(&db, id, NOW).await.unwrap();
    assert!(users::delete(&db, id).await.unwrap());
    assert_eq!(
        usable(&db, &token, NOW).await.unwrap(),
        Err(Unusable::NotFound)
    );
}

#[tokio::test]
async fn a_new_password_ends_the_links_not_used() {
    let (_dir, db) = temp_db().await;
    let id = marco(&db).await;
    let (token, _) = create(&db, id, NOW).await.unwrap();
    users::set_password_hash(&db, id, "changed").await.unwrap();
    assert_eq!(
        usable(&db, &token, NOW).await.unwrap().unwrap_err(),
        Unusable::NotFound
    );
    assert_eq!(hash_of(&db, id).await.as_deref(), Some("changed"));
}
