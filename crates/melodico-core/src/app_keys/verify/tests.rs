use md5::{Digest, Md5};

use super::{Credentials, Refused, TOUCH_EVERY, Use, verify};
use crate::access::{Permission, Role};
use crate::app_keys::create;
use crate::app_keys::tests::{master, user};
use crate::crypto::MasterKey;
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::password;

const NOW: i64 = 1_800_000_000;
const SYMFONIUM: Use<'static> = Use {
    ip: Some("192.0.2.7"),
    client: Some("Symfonium"),
    now: NOW,
};

fn token(key: &str, salt: &str) -> String {
    hex::encode(Md5::digest(format!("{key}{salt}")))
}

/// The user of `credentials`, or why they are refused.
async fn check(db: &Db, master: &MasterKey, credentials: Credentials<'_>) -> Result<i64, Refused> {
    verify(db, master, credentials, SYMFONIUM)
        .await
        .unwrap()
        .map(|verified| verified.user_id)
}

#[tokio::test]
async fn the_three_methods_sign_in_with_a_key() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "listener").await;
    create(&db, &master, anna, "Tablet", NOW).await.unwrap();
    let (key_id, key) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let verified = verify(&db, &master, Credentials::ApiKey(&key), SYMFONIUM)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((verified.user_id, verified.key_id), (anna, key_id));
    assert_eq!(verified.access.role, Role::Listener);
    let salt = "c19b2d";
    let upper = token(&key, salt).to_uppercase();
    let enc = format!("enc:{}", hex::encode(key.as_bytes()));
    for credentials in [
        Credentials::Token {
            username: "anna",
            token: &token(&key, salt),
            salt,
        },
        Credentials::Token {
            username: "ANNA",
            token: &upper,
            salt,
        },
        Credentials::Password {
            username: "anna",
            password: &key,
        },
        Credentials::Password {
            username: "Anna",
            password: &enc,
        },
    ] {
        assert_eq!(check(&db, &master, credentials).await, Ok(anna));
    }
}

#[tokio::test]
async fn wrong_credentials_are_refused() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    user(&db, "bruno", "user").await;
    let (_, key) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let wrong = format!("{}x", &key[1..]);
    for credentials in [
        Credentials::ApiKey(&wrong),
        Credentials::ApiKey(""),
        Credentials::Token {
            username: "anna",
            token: &token(&key, "a"),
            salt: "b",
        },
        Credentials::Token {
            username: "anna",
            token: "not hex",
            salt: "b",
        },
        Credentials::Token {
            username: "bruno",
            token: &token(&key, "a"),
            salt: "a",
        },
        Credentials::Password {
            username: "anna",
            password: &wrong,
        },
        Credentials::Password {
            username: "anna",
            password: "enc:zz",
        },
        Credentials::Password {
            username: "bruno",
            password: &key,
        },
        Credentials::Password {
            username: "nobody",
            password: &key,
        },
    ] {
        assert_eq!(check(&db, &master, credentials).await, Err(Refused::Wrong));
    }
}

#[tokio::test]
async fn the_account_password_never_signs_in() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let secret = "correct horse battery";
    let hash = password::hash(secret);
    let anna = crate::users::create(
        &db,
        crate::users::NewUser {
            username: "anna",
            display_name: "Anna",
            role: "user",
            password_hash: Some(&hash),
        },
    )
    .await
    .unwrap();
    create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let enc = format!("enc:{}", hex::encode(secret));
    for credentials in [
        Credentials::ApiKey(secret),
        Credentials::Token {
            username: "anna",
            token: &token(secret, "s"),
            salt: "s",
        },
        Credentials::Password {
            username: "anna",
            password: secret,
        },
        Credentials::Password {
            username: "anna",
            password: &enc,
        },
    ] {
        assert_eq!(check(&db, &master, credentials).await, Err(Refused::Wrong));
    }
}

#[tokio::test]
async fn a_revoked_key_a_disabled_user_and_another_master_key_are_refused() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let bruno = user(&db, "bruno", "user").await;
    let (id, revoked) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    crate::app_keys::revoke(&db, anna, id, NOW).await.unwrap();
    let (_, disabled) = create(&db, &master, bruno, "Telefono", NOW).await.unwrap();
    sqlx::query!("UPDATE users SET disabled = 1 WHERE id = ?", bruno)
        .execute(db.write())
        .await
        .unwrap();
    for credentials in [
        Credentials::ApiKey(&revoked),
        Credentials::Password {
            username: "anna",
            password: &revoked,
        },
        Credentials::ApiKey(&disabled),
        Credentials::Password {
            username: "bruno",
            password: &disabled,
        },
    ] {
        assert_eq!(check(&db, &master, credentials).await, Err(Refused::Wrong));
    }
    let (_, key) = create(&db, &master, anna, "Tablet", NOW).await.unwrap();
    let other = crate::app_keys::tests::master(&dir, 2);
    for credentials in [
        Credentials::ApiKey(&key),
        Credentials::Password {
            username: "anna",
            password: &key,
        },
    ] {
        assert_eq!(check(&db, &other, credentials).await, Err(Refused::Wrong));
    }
}

#[tokio::test]
async fn a_key_without_app_access_is_forbidden() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (_, key) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let overrides = format!(r#"{{"{}": false}}"#, Permission::AppAccess.as_str());
    sqlx::query!(
        "UPDATE users SET perm_overrides = ? WHERE id = ?",
        overrides,
        anna
    )
    .execute(db.write())
    .await
    .unwrap();
    for credentials in [
        Credentials::ApiKey(&key),
        Credentials::Password {
            username: "anna",
            password: &key,
        },
    ] {
        assert_eq!(
            check(&db, &master, credentials).await,
            Err(Refused::Forbidden)
        );
    }
}

#[tokio::test]
async fn a_use_is_recorded_at_most_once_a_minute() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (id, key) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let last_use = || async {
        sqlx::query!(
            "SELECT last_used_at, last_ip, last_client FROM app_keys WHERE id = ?",
            id
        )
        .fetch_one(db.read())
        .await
        .map(|row| (row.last_used_at, row.last_ip, row.last_client))
        .unwrap()
    };
    let at = |now: i64, client: &'static str| Use {
        ip: Some("192.0.2.7"),
        client: Some(client),
        now,
    };
    let sign_in = |from| verify(&db, &master, Credentials::ApiKey(&key), from);
    sign_in(at(NOW, "Symfonium")).await.unwrap().unwrap();
    let first = (
        Some(NOW),
        Some("192.0.2.7".to_owned()),
        Some("Symfonium".to_owned()),
    );
    assert_eq!(last_use().await, first);
    sign_in(at(NOW + TOUCH_EVERY - 1, "Feishin"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(last_use().await, first, "not again within a minute");
    let long = "x".repeat(300);
    let from = Use {
        ip: None,
        client: Some(&long),
        now: NOW + TOUCH_EVERY,
    };
    sign_in(from).await.unwrap().unwrap();
    let (used, ip, client) = last_use().await;
    assert_eq!((used, ip), (Some(NOW + TOUCH_EVERY), None));
    assert_eq!(client.unwrap().len(), 100, "a long client name is cut");
}
