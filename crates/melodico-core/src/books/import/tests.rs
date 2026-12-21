use super::*;
use crate::db::testing::temp_db;
use serde_json::Value;

#[test]
fn compares_each_field_with_the_files() {
    let file = FileValues {
        authors: vec!["Ada".into()],
        year: Some(1980),
        description: Some(" Plot ".into()),
    };
    let equal = Offered {
        authors: vec!["ada".into()],
        year: Some(1980),
        description: Some("Plot".into()),
    };
    let other = Offered {
        authors: vec!["Other".into()],
        year: Some(1970),
        description: Some("New".into()),
    };
    let empty = FileValues::default();
    for mode in [Mode::Replace, Mode::Fill] {
        let changed = if mode == Mode::Replace {
            Outcome::Replaced
        } else {
            Outcome::Kept
        };
        for (left, right, outcome) in [
            (&empty, &empty, Outcome::Same),
            (&file, &equal, Outcome::Same),
            (&empty, &file, Outcome::Added),
            (&file, &empty, Outcome::Kept),
            (&file, &other, changed),
        ] {
            let comparison = rows(left, right, mode, str::to_lowercase);
            assert_eq!(comparison.len(), 3);
            for row in comparison {
                assert_eq!(row.outcome, outcome);
                assert_eq!(
                    row.result,
                    if matches!(outcome, Outcome::Added | Outcome::Replaced) {
                        row.provider
                    } else {
                        row.file
                    }
                );
            }
        }
    }
}

#[tokio::test]
async fn reimport_replaces_only_the_overrides_and_reuses_the_work() {
    let (_dir, db) = temp_db().await;
    sqlx::raw_sql(
        r#"INSERT INTO users(id,username,display_name) VALUES(1,'ada','Ada');
        INSERT INTO audiobooks(folder_path,title,duration_ms,kind,file_values) VALUES
        ('a','One',1,'files','{"authors":["File"],"year":1999}'),('b','Two',2,'files','{}');"#,
    )
    .execute(db.write())
    .await
    .unwrap();
    let w = Work {
        id: "w".into(),
        aliases: vec![],
        title: "Work".into(),
        subtitle: None,
        description: Some("Plot".into()),
        first_publish_year: Some(1980),
        subjects: vec![],
        cover_ids: vec![],
        author_ids: vec![],
        links: vec![],
        fetched_at: 12,
    };
    let mut plan = Plan {
        book_id: 1,
        user_id: 1,
        provider: "p",
        mode: Mode::Replace,
        work: &w,
        rating: None,
        edition_count: 0,
        edition: None,
        authors: &[],
        cover: CoverChoice::Imported(Cover {
            reference: "5".into(),
            hash: "hash".into(),
            dominant_color: "#0044ff".into(),
        }),
        norm: str::to_lowercase,
    };
    sqlx::query("UPDATE audiobooks SET cover_hash='file', dominant_color='#ff4400' WHERE id=1")
        .execute(db.write())
        .await
        .unwrap();
    assert!(apply(&db, &plan).await.unwrap().cover);
    let imported = crate::audiobooks::detail(&db, 1, 1).await.unwrap().book;
    assert_eq!(imported.dominant_color.as_deref(), Some("#0044ff"));
    assert_eq!(imported.ambient_color, crate::color::ambient_hex("#0044ff"));
    let (year, hash): (i64, String) = sqlx::query_as(
        "SELECT year,json_extract(override_values,'$.cover_hash') FROM audiobooks WHERE id=1",
    )
    .fetch_one(db.read())
    .await
    .unwrap();
    assert_eq!((year, hash), (1980, "hash".into()));
    plan.mode = Mode::Fill;
    plan.cover = CoverChoice::Files;
    assert!(!apply(&db, &plan).await.unwrap().cover);
    let file = crate::audiobooks::detail(&db, 1, 1).await.unwrap().book;
    assert_eq!(file.cover_hash.as_deref(), Some("file"));
    assert_eq!(file.dominant_color.as_deref(), Some("#ff4400"));
    assert_eq!(file.ambient_color, crate::color::ambient_hex("#ff4400"));
    let (year, values, description): (i64, String, String) =
        sqlx::query_as("SELECT year,override_values,description FROM audiobooks WHERE id=1")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(year, 1999);
    assert_eq!(description, "Plot");
    assert_eq!(
        serde_json::from_str::<Value>(&values).unwrap(),
        json!({"description":"Plot"})
    );
    assert_eq!(file_values(&db, 1).await.unwrap().year, Some(1999));
    plan.book_id = 2;
    apply(&db, &plan).await.unwrap();
    let counts: (i64, i64) =
        sqlx::query_as("SELECT count(*),(SELECT count(*) FROM book_works) FROM audiobook_imports")
            .fetch_one(db.read())
            .await
            .unwrap();
    assert_eq!(counts, (2, 1));
    plan.book_id = 3;
    assert!(matches!(apply(&db, &plan).await, Err(Error::NotFound)));
}
