use std::path::Path;

use super::{ALPHABET, Preset, digest, new_code, preset_admin};
use crate::config::{InitialAdmin, Secret};
use crate::db::testing::temp_db;
use crate::password::{self, Verified};
use crate::users::{self, NewUser};

const PASSWORD: &str = "correct horse battery";

fn preset(username: &str, password_file: &Path) -> InitialAdmin {
    InitialAdmin {
        username: username.to_owned(),
        password: None,
        password_file: Some(password_file.to_path_buf()),
    }
}

/// The password hash and role of `username`.
async fn hash_and_role(db: &crate::db::Db, username: &str) -> (Option<String>, String) {
    let found = users::credentials(db, username).await.unwrap().unwrap();
    let user = users::by_id(db, found.user_id).await.unwrap().unwrap();
    (found.password_hash, user.access.role.as_str().to_owned())
}

#[test]
fn a_code_is_two_groups_of_four_unambiguous_characters() {
    for _ in 0..100 {
        let code = new_code();
        let (first, second) = code.split_once('-').unwrap();
        assert_eq!((first.len(), second.len()), (4, 4), "{code}");
        assert!(
            first
                .bytes()
                .chain(second.bytes())
                .all(|c| ALPHABET.contains(&c)),
            "{code}"
        );
        assert!(!code.contains(['0', 'O', '1', 'I']), "{code}");
    }
}

#[test]
fn codes_differ() {
    assert_ne!(new_code(), new_code());
}

#[test]
fn a_code_matches_in_any_case_with_or_without_the_dash() {
    let expected = digest("ABCD-EFGH");
    for typed in ["abcd-efgh", "ABCDEFGH", " abcd efgh ", "AbCd-EfGh\n"] {
        assert_eq!(digest(typed), expected, "{typed:?}");
    }
    assert_ne!(digest("ABCD-EFGJ"), expected);
    assert_eq!(expected.len(), 64);
    assert!(!expected.contains("ABCD"));
}

#[tokio::test]
async fn the_preset_admin_is_created_once_with_the_password_of_the_file() {
    let (dir, db) = temp_db().await;
    let file = dir.path().join("admin-password");
    // As sops-nix and Docker secrets write it: with a final line break.
    std::fs::write(&file, format!("{PASSWORD}\n")).unwrap();
    let Preset::Created(id) = preset_admin(&db, &preset("admin", &file)).await.unwrap() else {
        panic!("not created");
    };
    let (hash, role) = hash_and_role(&db, "admin").await;
    assert_eq!(role, "admin");
    assert_eq!(
        password::verify(PASSWORD, hash.as_deref()),
        Verified::Right { rehash: false }
    );
    // A second start with another password changes nothing.
    std::fs::write(&file, "another password, longer").unwrap();
    let again = preset_admin(&db, &preset("ADMIN", &file)).await.unwrap();
    assert_eq!(again, Preset::Exists);
    assert_eq!(hash_and_role(&db, "admin").await.0, hash);
    assert_eq!(
        users::by_id(&db, id).await.unwrap().unwrap().username,
        "admin"
    );
}

#[tokio::test]
async fn the_password_can_come_from_the_environment() {
    let (_dir, db) = temp_db().await;
    let preset = InitialAdmin {
        username: "admin".to_owned(),
        password: Some(Secret::new(PASSWORD)),
        password_file: None,
    };
    assert!(matches!(
        preset_admin(&db, &preset).await.unwrap(),
        Preset::Created(_)
    ));
    let (hash, _) = hash_and_role(&db, "admin").await;
    assert_eq!(
        password::verify(PASSWORD, hash.as_deref()),
        Verified::Right { rehash: false }
    );
    let weak = InitialAdmin {
        username: "other".to_owned(),
        password: Some(Secret::new("secret")),
        password_file: None,
    };
    let error = preset_admin(&db, &weak).await.unwrap_err();
    assert!(
        error.starts_with("MELODICO_INITIAL_ADMIN__PASSWORD: "),
        "{error}"
    );
    assert!(!error.contains("secret"), "{error}");
}

#[tokio::test]
async fn an_existing_user_stays_as_it_is() {
    let (dir, db) = temp_db().await;
    let user = NewUser {
        username: "giulia",
        display_name: "giulia",
        role: "user",
        password_hash: Some("hash"),
    };
    users::create(&db, user).await.unwrap();
    let file = dir.path().join("admin-password");
    std::fs::write(&file, PASSWORD).unwrap();
    let preset = preset("giulia", &file);
    assert_eq!(preset_admin(&db, &preset).await.unwrap(), Preset::Exists);
    assert_eq!(
        hash_and_role(&db, "giulia").await,
        (Some("hash".to_owned()), "user".to_owned())
    );
    assert!(!users::admin_exists(&db).await.unwrap());
}

#[tokio::test]
async fn a_missing_file_or_a_weak_password_is_a_clear_error() {
    let (dir, db) = temp_db().await;
    let missing = dir.path().join("missing");
    let error = preset_admin(&db, &preset("admin", &missing))
        .await
        .unwrap_err();
    assert!(
        error.starts_with("initial_admin.password_file: "),
        "{error}"
    );
    assert!(error.contains(&missing.display().to_string()), "{error}");
    assert!(error.contains("cannot read it"), "{error}");
    let short = dir.path().join("short");
    std::fs::write(&short, "secret\n").unwrap();
    let error = preset_admin(&db, &preset("admin", &short))
        .await
        .unwrap_err();
    assert!(
        error.ends_with("the password needs at least 10 characters"),
        "{error}"
    );
    assert!(!error.contains("secret"), "{error}");
    let error = preset_admin(&db, &preset(" ", &short)).await.unwrap_err();
    assert_eq!(error, "initial_admin.username: must not be empty");
    assert!(!users::admin_exists(&db).await.unwrap());
}
