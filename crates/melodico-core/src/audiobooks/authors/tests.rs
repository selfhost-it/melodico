use std::time::Duration;

use super::*;
use crate::db::{FILE, testing::temp_db};
use sqlx::{Connection, SqliteConnection};
use sqlx::{SqlitePool, migrate::Migrator, sqlite::SqliteConnectOptions};

// Exercise both branches of the scanner's upsert, including a change of credits.
async fn scan(db: &Db, authors: &str) {
    sqlx::query(
        "INSERT INTO audiobooks (id, folder_path, title, authors, narrators, series, series_index,
          year, genre, description, cover_source, cover_ref, cover_hash, duration_ms, format_summary, kind)
         VALUES (1,'book','Book',?,'[]',NULL,NULL,NULL,NULL,NULL,'none',NULL,NULL,1000,NULL,'files')
         ON CONFLICT(id) DO UPDATE SET folder_path=excluded.folder_path, title=excluded.title,
          authors=excluded.authors, narrators=excluded.narrators, series=excluded.series,
          series_index=excluded.series_index, year=excluded.year, genre=excluded.genre,
          description=excluded.description, cover_source=excluded.cover_source, cover_ref=excluded.cover_ref,
          cover_hash=excluded.cover_hash, duration_ms=excluded.duration_ms,
          format_summary=excluded.format_summary, kind=excluded.kind, missing_since=NULL
         RETURNING id",
    )
    .bind(authors)
    .execute(db.write())
    .await
    .unwrap();
}

#[tokio::test]
async fn scans_preserve_identity_across_retagging_and_absence() {
    let (_dir, db) = temp_db().await;
    scan(&db, r#"["Ada North","","  ","ADA NORTH"]"#).await;
    let original = list(&db).await.unwrap().items;
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].name, "Ada North");

    scan(&db, r#"["Mia Vale"]"#).await;
    let changed = list(&db).await.unwrap().items;
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].name, "Mia Vale");
    sqlx::query("UPDATE audiobooks SET missing_since=1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(list(&db).await.unwrap().items.is_empty());

    scan(&db, r#"["ADA NORTH"]"#).await;
    let restored = list(&db).await.unwrap().items;
    assert_eq!(restored[0].id, original[0].id);
    assert_eq!(restored[0].name, "Ada North");
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audiobook_authors")
        .fetch_one(db.read())
        .await
        .unwrap();
    assert_eq!(count, 2);
}

#[tokio::test]
async fn existing_books_gain_authors_in_credit_order_without_a_scan() {
    let dir = tempfile::tempdir().unwrap();
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(dir.path().join(FILE))
            .create_if_missing(true),
    )
    .await
    .unwrap();
    let before = sqlx::migrate!()
        .iter()
        .filter(|m| m.version <= 29)
        .cloned()
        .collect();
    Migrator::with_migrations(before).run(&pool).await.unwrap();
    sqlx::raw_sql(
        r#"INSERT INTO audiobooks(folder_path,title,authors,kind,duration_ms) VALUES
           ('a','A','["Mia Vale","Ada North"]','files',1000),
           ('b','B','["ADA NORTH"]','files',2000)"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let db = Db::open(dir.path()).await.unwrap();
    let authors = list(&db).await.unwrap().items;
    assert_eq!(authors.len(), 2);
    assert_eq!(authors[0].name, "Mia Vale");
    assert_eq!(authors[1].name, "Ada North");
}

fn names(name: Option<&str>, sort: Option<&str>) -> AudiobookAuthorEdit {
    AudiobookAuthorEdit {
        name: name.map(str::to_owned),
        sort_name: sort.map(str::to_owned),
    }
}

#[tokio::test]
async fn display_and_sort_names_are_optional_and_independent_of_credits() {
    let (_dir, db) = temp_db().await;
    scan(&db, r#"["Ada North"]"#).await;
    let original = detail(&db, 1).await.unwrap();
    assert_eq!(original.name, original.tag_name);
    let updated = edit(&db, 1, &names(Some(" A. North "), Some(" North, A. ")))
        .await
        .unwrap();
    assert_eq!(updated.tag_name, "Ada North");
    assert_eq!(updated.name, "A. North");
    assert_eq!(updated.sort_name.as_deref(), Some("North, A."));
    scan(&db, r#"["ADA NORTH"]"#).await;
    let entry = &list(&db).await.unwrap().items[0];
    assert_eq!(entry.name, updated.name);
    assert_eq!(entry.tag_name, original.tag_name);
    assert_eq!(entry.sort_name, updated.sort_name);
    assert_eq!(detail(&db, 1).await.unwrap().name, updated.name);
    let reset = edit(&db, 1, &names(None, Some("  "))).await.unwrap();
    assert_eq!(reset.name, updated.name);
    assert!(reset.sort_name.is_none());
    let reset = edit(&db, 1, &names(Some(" "), None)).await.unwrap();
    assert_eq!(reset.name, original.name);
    sqlx::query("UPDATE audiobooks SET missing_since=1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(matches!(detail(&db, 1).await, Err(Error::NotFound)));
    assert!(matches!(
        edit(&db, 1, &names(Some("Hidden"), None)).await,
        Err(Error::NotFound)
    ));
}

#[tokio::test]
async fn each_name_is_limited_to_two_hundred_characters_after_trimming() {
    let (_dir, db) = temp_db().await;
    scan(&db, r#"["Ada North"]"#).await;
    let name = "è".repeat(200);
    let valid = format!(" {name} ");
    let long = "è".repeat(201);
    let result = edit(&db, 1, &names(Some(&valid), Some(&valid)))
        .await
        .unwrap();
    assert_eq!(result.name, name);
    assert_eq!(result.sort_name.as_deref(), Some(name.as_str()));
    for change in [names(Some(&long), None), names(Some("Other"), Some(&long))] {
        assert!(matches!(
            edit(&db, 1, &change).await,
            Err(Error::Invalid(_))
        ));
    }
    assert_eq!(detail(&db, 1).await.unwrap().name, name);
}

/// Another process is writing when a portrait is saved: the save waits for it. With a deferred `BEGIN` it read
/// first, and its write failed at once with "database is locked".
#[tokio::test]
async fn a_portrait_waits_for_another_process_that_writes() {
    let (dir, db) = temp_db().await;
    scan(&db, r#"["Ada North"]"#).await;
    let options = SqliteConnectOptions::new().filename(dir.path().join(FILE));
    let mut other = SqliteConnection::connect_with(&options).await.unwrap();
    let writing = other.begin_with("BEGIN IMMEDIATE").await.unwrap();
    let saving = tokio::spawn({
        let db = db.clone();
        async move {
            let photo = CoverFile {
                reference: "ada.jpg".to_owned(),
                hash: "hash".to_owned(),
            };
            set_image(&db, 1, Some(&photo)).await
        }
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    writing.commit().await.unwrap();
    let previous = saving.await.unwrap().expect("the portrait is saved after");
    assert_eq!(previous, None);
    let saved = image(&db, 1).await.unwrap().expect("a portrait");
    assert_eq!(saved.reference, "ada.jpg");
}
