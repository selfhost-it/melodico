use super::*;
use melodico_scanner::{artists, portable as documents};

#[tokio::test]
async fn resolving_a_document_conflict_allows_the_pending_picture_and_its_original_date() {
    for missing in [false, true] {
        deferred(missing).await;
    }
}

async fn deferred(missing: bool) {
    let (_server, app, id, admin, url) = setup().await;
    destination(&app, Destination::Album, Destination::Album).await;
    let mut body = import_body(&app, &admin, id).await;
    body["use_cover"] = json!(false);
    assert_eq!(
        post(&app, &admin, &format!("{url}/import"), &body).await.0,
        200
    );
    let root = app.music_dir();
    let dir = root.join(DIR);
    let previous = document(&dir);
    let pending = if missing {
        fs::remove_file(dir.join(DOC)).unwrap();
        let state = sync::recovery::refresh(&app.db, &root, id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(state.issue.as_deref(), Some("missing"));
        state
    } else {
        let mut state = state(&app, id).await;
        state.conflicts.push("/album/title".into());
        state
    };
    let bytes = jpeg([10, 30, 70]);
    fs::write(app.data_dir().join("deezer/artists/91.jpg"), &bytes).unwrap();
    let mut tx = app.db.begin_write().await.unwrap();
    documents::save(&mut tx, id, &pending).await.unwrap();
    let artist = artists::main_artist(&mut tx, id).await.unwrap().unwrap();
    sqlx::query("UPDATE artists SET image_ref='91',deezer_artist_id=91 WHERE id=?")
        .bind(artist)
        .execute(&mut *tx)
        .await
        .unwrap();
    artists::confirm(&mut tx, artist, NEW).await.unwrap();
    artists::portraits::select(&mut tx, artist, 91, &hash(&bytes), NEW, None)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    artists::propagate(&app.db, &root, Some(app.data_dir()), Some(artist), || false)
        .await
        .unwrap();
    if missing {
        assert!(!dir.join(DOC).exists());
    } else {
        assert_eq!(document(&dir), previous);
    }
    assert_eq!(fs::read(dir.join(PHOTO)).unwrap(), jpeg([40, 40, 200]));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM artist_updates WHERE portrait AND metadata"
        )
        .fetch_one(app.db.read())
        .await
        .unwrap(),
        1
    );
    assert!(
        sync::recovery::apply(&app.db, &root, id, pending, Destination::Album)
            .await
            .unwrap()
    );
    job::retry_music(&app.db, &root, app.data_dir(), || false)
        .await
        .unwrap();
    assert_eq!(fs::read(dir.join(PHOTO)).unwrap(), bytes);
    assert_eq!(document(&dir)["artist"]["deezerId"]["value"], 91);
    assert_eq!(
        document(&dir)["artist"]["photo"],
        json!({"path":PHOTO,"updatedAt":NEW,"sha256":hash(&bytes)})
    );
}

#[tokio::test]
async fn disappearance_of_the_latest_or_tied_album_reselects_the_surviving_copy() {
    for second in [NEW, OLD] {
        let app = TestApp::start().await;
        for i in 1..=8 {
            song(&app, &format!("Filler {i}"), i, "Someone");
        }
        for (i, (folder, date, shade)) in (10..).zip([("A", OLD, 20), ("B", second, 40)]) {
            song(&app, folder, i, "Synth Quartet");
            let path = app.music_dir().join(folder);
            fs::write(path.join(PHOTO), jpeg([1, 2, shade])).unwrap();
            let doc = json!({"format":"melodico","schemaVersion":2,"type":"album","album":{},
                "artist":{"id":"02712537-abce-454a-a0ff-9abcdeffedcb",
                "biography":{"value":folder,"source":"manual"},"updatedAt":date,
                "photo":{"path":PHOTO,"updatedAt":date}}});
            fs::write(path.join(DOC), doc.to_string()).unwrap();
        }
        scan(&app).await;
        assert_eq!(conflicts(&app).await, if second == OLD { 2 } else { 0 });
        fs::rename(app.music_dir().join("B"), app.music_dir().join(".offline")).unwrap();
        scan(&app).await;
        assert_eq!(conflicts(&app).await, 0);
        let id:i64=sqlx::query_scalar("SELECT a.album_artist_id FROM albums a JOIN folders f ON a.folder_id=f.id WHERE f.path='A'").fetch_one(app.db.read()).await.unwrap();
        let image = melodico_core::library::artists::image_ref(&app.db, id)
            .await
            .unwrap();
        assert_eq!(image, Some(format!("local-{}", hash(&jpeg([1, 2, 20])))));
        let profile = melodico_core::library::artists::profile(&app.db, id)
            .await
            .unwrap();
        assert_eq!(profile.0.as_deref(), Some("A"));
    }
}
