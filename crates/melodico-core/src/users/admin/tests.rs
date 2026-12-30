use super::{
    Counts, Error, RightsPatch, counts, delete, list, rights, set_disabled, set_rights,
    update_rights,
};
use crate::access::{
    Libraries, Overrides, Permission, Quality, Rights, Role, effective_permissions,
};
use crate::db::Db;
use crate::db::testing::{LIBRARY, temp_db};
use crate::playlists::Changed;
use crate::sessions::{self, NewSession};
use crate::users::{self, NewUser};

async fn user(db: &Db, username: &str, role: &str) -> i64 {
    let user = NewUser {
        username,
        display_name: username,
        role,
        password_hash: Some("hash"),
    };
    users::create(db, user).await.unwrap()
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

async fn sql(db: &Db, statements: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(statements.to_owned()))
        .execute(db.write())
        .await
        .unwrap();
}

fn listener() -> Rights {
    Rights {
        role: Role::Listener,
        overrides: Overrides::from([(Permission::UseAi, true), (Permission::AppAccess, false)]),
        libraries: Libraries {
            radio: false,
            ..Libraries::ALL
        },
        max_quality: Quality::Kbps128,
    }
}

#[tokio::test]
async fn the_rights_of_a_user_are_saved() {
    let (_dir, db) = temp_db().await;
    let id = user(&db, "giulia", "user").await;
    assert_eq!(set_rights(&db, id, &listener()).await, Ok(()));
    assert_eq!(rights(&db, id).await, Ok(listener()));
    let access = users::by_id(&db, id).await.unwrap().unwrap().access;
    assert_eq!(access.role, Role::Listener);
    assert_eq!(
        access.permissions,
        effective_permissions(Role::Listener, &listener().overrides)
    );
    assert_eq!(access.libraries, listener().libraries);
    assert_eq!(access.max_quality, Quality::Kbps128);
    assert_eq!(
        set_rights(&db, id + 1, &listener()).await,
        Err(Error::NotFound)
    );
    assert_eq!(rights(&db, id + 1).await, Err(Error::NotFound));
}

#[tokio::test]
async fn a_patch_writes_only_its_fields_so_a_concurrent_change_stays() {
    let (_dir, db) = temp_db().await;
    user(&db, "giulia", "admin").await;
    let marco = user(&db, "marco", "admin").await;
    // One admin demotes Marco while another one, who read him as an admin, sets his quality.
    let demote = RightsPatch {
        role: Some(Role::User),
        ..RightsPatch::default()
    };
    assert_eq!(update_rights(&db, marco, &demote).await, Ok(()));
    let quality = RightsPatch {
        max_quality: Some(Quality::Kbps320),
        ..RightsPatch::default()
    };
    assert_eq!(update_rights(&db, marco, &quality).await, Ok(()));
    let after = rights(&db, marco).await.unwrap();
    assert_eq!(
        (after.role, after.max_quality),
        (Role::User, Quality::Kbps320)
    );
    assert_eq!(after.libraries, Libraries::ALL);
    assert_eq!(
        update_rights(&db, 999, &quality).await,
        Err(Error::NotFound)
    );
}

#[tokio::test]
async fn the_last_enabled_admin_keeps_the_role_stays_enabled_and_is_not_deleted() {
    let (_dir, db) = temp_db().await;
    let giulia = user(&db, "giulia", "admin").await;
    // A disabled admin does not count.
    let marco = user(&db, "marco", "admin").await;
    assert_eq!(set_disabled(&db, marco, true).await, Ok(()));
    session(&db, giulia, "s1").await;

    assert_eq!(
        set_rights(&db, giulia, &listener()).await,
        Err(Error::LastAdmin)
    );
    assert_eq!(rights(&db, giulia).await.unwrap().role, Role::Admin);
    let quality = RightsPatch {
        max_quality: Some(Quality::Kbps128),
        ..RightsPatch::default()
    };
    assert_eq!(update_rights(&db, giulia, &quality).await, Ok(()));
    assert_eq!(set_disabled(&db, giulia, true).await, Err(Error::LastAdmin));
    assert!(
        sessions::active(&db, "s1", 1_000).await.unwrap().is_some(),
        "a refused change ends no session"
    );
    assert_eq!(delete(&db, giulia).await, Err(Error::LastAdmin));
    assert!(users::admin_exists(&db).await.unwrap());

    // The disabled admin may lose the role or go.
    assert_eq!(set_rights(&db, marco, &listener()).await, Ok(()));
    assert_eq!(delete(&db, marco).await, Ok(vec![]));

    // With another enabled admin, the first one may be demoted.
    let sara = user(&db, "sara", "admin").await;
    assert_eq!(set_rights(&db, giulia, &listener()).await, Ok(()));
    assert_eq!(delete(&db, sara).await, Err(Error::LastAdmin));
    assert_eq!(delete(&db, 999).await, Err(Error::NotFound));
    assert_eq!(set_disabled(&db, 999, true).await, Err(Error::NotFound));
}

#[tokio::test]
async fn a_disabled_user_loses_its_sessions_and_may_be_enabled_again() {
    let (_dir, db) = temp_db().await;
    let marco = user(&db, "marco", "user").await;
    session(&db, marco, "s1").await;
    assert_eq!(set_disabled(&db, marco, true).await, Ok(()));
    assert!(users::by_id(&db, marco).await.unwrap().unwrap().disabled);
    assert_eq!(sessions::list(&db, marco, 1_000).await.unwrap(), vec![]);
    assert_eq!(set_disabled(&db, marco, false).await, Ok(()));
    assert!(!users::by_id(&db, marco).await.unwrap().unwrap().disabled);
}

#[tokio::test]
async fn a_deleted_user_takes_its_data_and_its_shared_playlists_with_it() {
    let (_dir, db) = temp_db().await;
    sql(&db, LIBRARY).await;
    let giulia = user(&db, "giulia", "admin").await;
    let marco = user(&db, "marco", "user").await;
    sql(
        &db,
        &format!(
            "INSERT INTO playlists (id, owner_id, name, shared) VALUES (7, {marco}, 'Mine', 0),
                 (8, {marco}, 'Ours', 1), (9, {giulia}, 'Hers', 1);
             INSERT INTO plays (user_id, track_id, played_at, source) VALUES ({marco}, 1, 10, 'web');
             INSERT INTO ratings (user_id, kind, ref_id, rating) VALUES ({marco}, 'track', 1, 5);"
        ),
    )
    .await;
    let gone = [(7, false), (8, true)].map(|(id, shared)| Changed { id, shared });
    assert_eq!(delete(&db, marco).await, Ok(gone.to_vec()));
    let left: (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM playlists), (SELECT count(*) FROM plays),
                (SELECT count(*) FROM ratings)",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!(left, (1, 0, 0));
    assert!(users::by_id(&db, marco).await.unwrap().is_none());
}

#[tokio::test]
async fn the_list_has_rights_activity_plays_and_shared_playlists() {
    let (_dir, db) = temp_db().await;
    sql(&db, LIBRARY).await;
    let marco = user(&db, "marco", "user").await;
    let anna = user(&db, "Anna", "admin").await;
    set_rights(&db, marco, &listener()).await.unwrap();
    sql(
        &db,
        &format!(
            "UPDATE users SET email = 'marco@casa.lan', last_seen_at = 500 WHERE id = {marco};
             INSERT INTO app_keys (user_id, name, key_ciphertext, key_lookup, created_at,
                                   last_used_at)
                 VALUES ({marco}, 'Telefono', 'x', 'l1', 1, 900);
             INSERT INTO plays (user_id, track_id, played_at, source) VALUES
                 ({marco}, 1, 10, 'web'), ({marco}, 2, 20, 'subsonic');
             INSERT INTO playlists (owner_id, name, shared) VALUES ({marco}, 'A', 1),
                 ({marco}, 'B', 0);"
        ),
    )
    .await;
    let users = list(&db).await.unwrap();
    assert_eq!(
        users.iter().map(|u| u.id).collect::<Vec<_>>(),
        [anna, marco],
        "by display name, in any case"
    );
    let (anna, marco) = (&users[0], &users[1]);
    assert_eq!(anna.rights.role, Role::Admin);
    assert_eq!(
        (anna.last_seen_at, anna.plays, anna.shared_playlists),
        (None, 0, 0)
    );
    assert_eq!(marco.rights, listener());
    assert_eq!(marco.email.as_deref(), Some("marco@casa.lan"));
    assert_eq!(marco.last_seen_at, Some(900), "an app key counts");
    assert_eq!((marco.plays, marco.shared_playlists), (2, 1));
    assert!(!marco.disabled && !marco.oidc && marco.created_at > 0);
}

#[tokio::test]
async fn the_libraries_count_their_tracks_and_stations() {
    let (_dir, db) = temp_db().await;
    let empty = Counts {
        tracks: 0,
        audiobooks: 0,
        stations: 0,
    };
    assert_eq!(counts(&db).await, Ok(empty));
    sql(&db, LIBRARY).await;
    let owner = user(&db, "giulia", "admin").await;
    sql(
        &db,
        &format!(
            "UPDATE tracks SET missing_since = 1 WHERE id = 2;
             INSERT INTO radio_custom_stations (id, owner_id, name, url, published) VALUES
                 ('a', {owner}, 'A', 'http://a', 1), ('b', {owner}, 'B', 'http://b', 0);"
        ),
    )
    .await;
    let found = counts(&db).await.unwrap();
    assert_eq!((found.tracks, found.stations), (1, 1));
}

#[tokio::test]
async fn a_restored_metadata_override_cannot_grant_access_to_an_active_session() {
    async fn check(db: &Db, id: i64, expected: &Rights) {
        assert_eq!(&rights(db, id).await.unwrap(), expected);
        assert_eq!(&list(db).await.unwrap()[0].rights, expected);
        let active = sessions::active(db, "existing", 1_001)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(active.access, expected.access());
    }

    let (dir, db) = temp_db().await;
    let id = user(&db, "giulia", "user").await;
    session(&db, id, "existing").await;
    let mut expected = listener();
    expected.role = Role::User;
    set_rights(&db, id, &expected).await.unwrap();
    sql(&db, r#"UPDATE users SET perm_overrides = '{"edit_metadata":true,"use_ai":true,"app_access":false}'"#).await;

    check(&db, id, &expected).await;
    db.close().await;
    let file = dir.path().join("melodico.db");
    let name = "melodico-20261217-0400.db";
    std::fs::copy(&file, dir.path().join(format!("restore-{name}"))).unwrap();
    let db = Db::open(dir.path()).await.unwrap();
    check(&db, id, &expected).await;
    set_rights(&db, id, &listener()).await.unwrap();
    db.close().await;
    assert_eq!(
        crate::backup::restore::apply_pending(dir.path()).as_deref(),
        Some(name)
    );
    let db = Db::open(dir.path()).await.unwrap();
    check(&db, id, &expected).await;
}
