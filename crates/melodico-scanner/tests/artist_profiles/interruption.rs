//! Abort the selection transaction after an observation is durable. Reopening
//! the database then sees exactly the commits that survived the interruption.
use super::*;
use melodico_core::{db::Db, library::artists as catalog};

async fn library() -> Lib {
    let lib = Lib::new().await;
    lib.add("One/1.flac", 440, 1, &tags("Sea", "Paper Coast", "One"));
    lib.scan().await;
    lib
}

fn add_document(lib: &Lib) {
    let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
        "artist":{"biography":{"source":"manual","value":"A seaside duo"}}});
    fs::write(lib.path("One/melodico.json"), doc.to_string()).unwrap();
}

async fn interrupt_selection(lib: &mut Lib) {
    let error = lib.try_scan().await.unwrap_err();
    assert!(
        error.to_string().contains("interrupted selection"),
        "{error}"
    );
    lib.db.close().await;
    lib.db = Db::open(lib.data_dir()).await.unwrap();
    assert_eq!(lib.count("SELECT count(*) FROM artist_refresh").await, 1);
    sqlx::raw_sql(
        "DROP TRIGGER interrupt_selection;
         CREATE TRIGGER unchanged_copy BEFORE UPDATE OF profile,photo_hash,stamp ON artist_copies
         BEGIN SELECT RAISE(ABORT,'unchanged file reprocessed'); END;",
    )
    .execute(lib.db.write())
    .await
    .unwrap();
}

#[tokio::test]
async fn portrait_without_a_document_recovers_after_interrupted_selection() {
    let mut lib = library().await;
    let id = main(&lib).await;
    let jpg = lib.path("One/artist.jpg");
    synthlib::image::write("#a02020", &jpg).unwrap();
    let hash = melodico_scanner::covers::hash(&fs::read(jpg).unwrap());
    sqlx::raw_sql(
        "CREATE TRIGGER interrupt_selection BEFORE UPDATE OF image_ref ON artists
         WHEN NEW.image_ref LIKE 'local-%'
         BEGIN SELECT RAISE(ABORT,'interrupted selection'); END;",
    )
    .execute(lib.db.write())
    .await
    .unwrap();
    interrupt_selection(&mut lib).await;
    assert_eq!(lib.count("SELECT count(*) FROM album_documents").await, 0);
    assert_eq!(
        lib.count(
            "SELECT count(*) FROM artist_copies WHERE photo_hash IS NOT NULL AND stamp IS NOT NULL"
        )
        .await,
        1
    );
    assert_eq!(catalog::image_ref(&lib.db, id).await.unwrap(), None);
    let report = lib.scan().await;
    assert_eq!((report.changed, report.added), (0, 0));
    assert_eq!(
        catalog::image_ref(&lib.db, id).await.unwrap(),
        Some(format!("local-{hash}"))
    );
    assert_eq!(lib.count("SELECT count(*) FROM artist_refresh").await, 0);
}

#[tokio::test]
async fn unchanged_document_recovers_after_interrupted_profile_selection() {
    let mut lib = library().await;
    let id = main(&lib).await;
    add_document(&lib);
    sqlx::raw_sql(
        "CREATE TRIGGER interrupt_selection BEFORE UPDATE OF profile ON artist_profiles
         WHEN NEW.profile IS NOT NULL
         BEGIN SELECT RAISE(ABORT,'interrupted selection'); END;",
    )
    .execute(lib.db.write())
    .await
    .unwrap();
    interrupt_selection(&mut lib).await;
    assert_eq!(
        lib.count(
            "SELECT count(*) FROM album_documents d JOIN artist_copies c USING(album_id)
        WHERE d.stamp IS NOT NULL AND c.profile IS NOT NULL"
        )
        .await,
        1
    );
    assert_eq!(catalog::profile(&lib.db, id).await.unwrap().0, None);
    let report = lib.scan().await;
    assert_eq!((report.changed, report.added), (0, 0));
    assert_eq!(
        catalog::profile(&lib.db, id).await.unwrap().0.as_deref(),
        Some("A seaside duo")
    );
    assert_eq!(lib.count("SELECT count(*) FROM artist_refresh").await, 0);
}

#[tokio::test]
async fn an_observation_cannot_commit_without_its_refresh_request() {
    for portrait in [false, true] {
        let lib = library().await;
        if portrait {
            synthlib::image::write("#a02020", &lib.path("One/artist.jpg")).unwrap();
        } else {
            add_document(&lib);
        }
        sqlx::raw_sql(
            "CREATE TRIGGER stop_queue BEFORE INSERT ON artist_refresh
             BEGIN SELECT RAISE(ABORT,'queue unavailable'); END;",
        )
        .execute(lib.db.write())
        .await
        .unwrap();
        let error = lib.try_scan().await.unwrap_err();
        assert!(error.to_string().contains("queue unavailable"), "{error}");
        assert_eq!(lib.count("SELECT count(*) FROM artist_copies").await, 0);
        assert_eq!(lib.count("SELECT count(*) FROM album_documents").await, 0);
        sqlx::query("DROP TRIGGER stop_queue")
            .execute(lib.db.write())
            .await
            .unwrap();
        lib.scan().await;
        assert_eq!(lib.count("SELECT count(*) FROM artist_copies").await, 1);
        assert_eq!(lib.count("SELECT count(*) FROM artist_refresh").await, 0);
    }
}
