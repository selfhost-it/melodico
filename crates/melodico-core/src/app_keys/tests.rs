use std::fs;

use tempfile::TempDir;

use super::{KEY_LEN, create, list, new_key, revoke};
use crate::crypto::MasterKey;
use crate::db::Db;
use crate::db::testing::temp_db;
use crate::users::{self, NewUser};

const NOW: i64 = 1_800_000_000;

/// The master key of `byte` repeated, in `dir`.
pub(super) fn master(dir: &TempDir, byte: u8) -> MasterKey {
    let file = dir.path().join(format!("master-{byte}.key"));
    fs::write(&file, hex::encode([byte; 32])).unwrap();
    MasterKey::load(Some(&file), dir.path()).unwrap()
}

pub(super) async fn user(db: &Db, username: &str, role: &str) -> i64 {
    let user = NewUser {
        username,
        display_name: username,
        role,
        password_hash: None,
    };
    users::create(db, user).await.unwrap()
}

#[test]
fn a_key_is_24_letters_and_digits() {
    let keys: Vec<_> = (0..200).map(|_| new_key()).collect();
    for key in &keys {
        assert_eq!(key.len(), KEY_LEN, "{}", key.as_str());
        assert!(
            key.bytes().all(|b| b.is_ascii_alphanumeric()),
            "{}",
            key.as_str()
        );
    }
    let all: String = keys.iter().map(|key| key.as_str()).collect();
    // 4800 random characters use every one of the 62.
    for c in ('A'..='Z').chain('a'..='z').chain('0'..='9') {
        assert!(all.contains(c), "{c} never appears");
    }
}

#[tokio::test]
async fn a_new_key_is_listed_without_the_key() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (id, key) = create(&db, &master, anna, "Symfonium · telefono", NOW)
        .await
        .unwrap();
    let keys = list(&db, &master, anna).await.unwrap();
    assert_eq!(keys.len(), 1);
    let listed = &keys[0];
    assert_eq!(listed.id, id);
    assert_eq!(listed.name, "Symfonium · telefono");
    assert_eq!(listed.created_at, NOW);
    assert_eq!(listed.last_used_at, None);
    assert_eq!(listed.hint.as_deref(), Some(&key[KEY_LEN - 4..]));
    let stored = sqlx::query!(
        "SELECT key_ciphertext, key_lookup FROM app_keys WHERE id = ?",
        id
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert!(!stored.key_ciphertext.contains(key.as_str()));
    assert!(stored.key_ciphertext.starts_with("v1:"));
    assert_eq!(stored.key_lookup, master.lookup(key.as_bytes()));
}

#[tokio::test]
async fn every_key_is_unique() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (_, one) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let (_, two) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    assert_ne!(one, two, "the same name, two keys");
    // Two rows with one lookup value cannot exist: an `apiKey` finds one key at most.
    let copy = sqlx::query!(
        "INSERT INTO app_keys (user_id, name, key_ciphertext, key_lookup, created_at)
         SELECT user_id, name, key_ciphertext, key_lookup, created_at FROM app_keys LIMIT 1"
    )
    .execute(db.write())
    .await;
    assert!(copy.unwrap_err().to_string().contains("UNIQUE"));
}

#[tokio::test]
async fn a_revoked_key_leaves_the_list() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let bruno = user(&db, "bruno", "user").await;
    let (id, _) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let (other, _) = create(&db, &master, anna, "Tablet", NOW + 1).await.unwrap();
    assert!(!revoke(&db, bruno, id, NOW).await.unwrap(), "not his key");
    assert!(revoke(&db, anna, id, NOW).await.unwrap());
    assert!(
        !revoke(&db, anna, id, NOW).await.unwrap(),
        "already revoked"
    );
    let keys = list(&db, &master, anna).await.unwrap();
    assert_eq!(keys.iter().map(|k| k.id).collect::<Vec<_>>(), [other]);
    assert_eq!(list(&db, &master, bruno).await.unwrap(), Vec::new());
}

#[tokio::test]
async fn with_another_master_key_the_keys_must_be_created_again() {
    let (dir, db) = temp_db().await;
    let anna = user(&db, "anna", "user").await;
    create(&db, &master(&dir, 1), anna, "Telefono", NOW)
        .await
        .unwrap();
    let keys = list(&db, &master(&dir, 2), anna).await.unwrap();
    assert_eq!(keys.len(), 1, "the key is still listed");
    assert_eq!(keys[0].hint, None);
}

#[tokio::test]
async fn deleting_a_user_deletes_its_keys() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    assert!(users::delete(&db, anna).await.unwrap());
    let left = sqlx::query_scalar!("SELECT count(*) FROM app_keys")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(left, 0);
}
