use super::signer;
use crate::access::Permission;
use crate::app_keys::tests::{master, user};
use crate::app_keys::{Refused, create, revoke};
use crate::db::testing::temp_db;

const NOW: i64 = 1_800_000_000;

#[tokio::test]
async fn a_key_signs_until_it_is_revoked() {
    let (dir, db) = temp_db().await;
    let other_master = master(&dir, 2);
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (one, _) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let (two, _) = create(&db, &master, anna, "Auto", NOW).await.unwrap();
    let first = signer(&db, &master, one).await.unwrap().ok().unwrap();
    assert_eq!(first.user_id, anna);
    let sig = first.sign("st-1");
    assert_eq!(sig.len(), 64);
    assert!(first.check("st-1", &sig));
    assert!(!first.check("st-2", &sig));
    assert!(!first.check("st-1", &sig[..62]));
    assert!(!first.check("st-1", "not hex"));
    // Another key signs otherwise; another master key cannot read the key.
    let other = signer(&db, &master, two).await.unwrap().ok().unwrap();
    assert!(!other.check("st-1", &sig));
    let elsewhere = signer(&db, &other_master, one).await.unwrap();
    assert!(matches!(elsewhere, Err(Refused::Wrong)));
    assert!(revoke(&db, anna, one, NOW).await.unwrap());
    assert!(matches!(
        signer(&db, &master, one).await.unwrap(),
        Err(Refused::Wrong)
    ));
    assert!(matches!(
        signer(&db, &master, 99).await.unwrap(),
        Err(Refused::Wrong)
    ));
}

#[tokio::test]
async fn a_user_without_app_access_signs_nothing() {
    let (dir, db) = temp_db().await;
    let master = master(&dir, 1);
    let anna = user(&db, "anna", "user").await;
    let (id, _) = create(&db, &master, anna, "Telefono", NOW).await.unwrap();
    let overrides = format!(r#"{{"{}": false}}"#, Permission::AppAccess.as_str());
    sqlx::query!(
        "UPDATE users SET perm_overrides = ? WHERE id = ?",
        overrides,
        anna
    )
    .execute(db.write())
    .await
    .unwrap();
    assert!(matches!(
        signer(&db, &master, id).await.unwrap(),
        Err(Refused::Forbidden)
    ));
}
