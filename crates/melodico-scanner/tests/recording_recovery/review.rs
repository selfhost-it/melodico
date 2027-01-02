use super::*;

#[tokio::test]
async fn read_errors_cannot_revalidate_a_legacy_unbound_recording() {
    let lib = setup("Song", Some(A), false).await;
    replace(&lib, 710, "Song", Some(B));
    lib.scan().await;
    lib.exec("UPDATE album_documents SET state=json_remove(state,'$.held')")
        .await;
    let original = fs::read(lib.path(DOC)).unwrap();
    fs::remove_file(lib.path(DOC)).unwrap();
    for issue in ["missing", "invalid", "unreadable"] {
        if issue == "invalid" {
            fs::write(lib.path(DOC), "{").unwrap();
        } else if issue == "unreadable" {
            fs::remove_file(lib.path(DOC)).unwrap();
            fs::create_dir(lib.path(DOC)).unwrap();
        }
        for _ in 0..2 {
            let state = refresh(&lib).await;
            assert_eq!(state.issue.as_deref(), Some(issue));
            assert_eq!(state.bindings[0], None);
            assert!(state.visible["tracks"][0]["guests"].is_null());
            assert!(state.visible["tracks"][0]["lyrics"].is_null());
            assert!(
                melodico_core::library::lyrics::source(&lib.db, 1)
                    .await
                    .unwrap()
                    .ambiguous
            );
        }
    }
    fs::remove_dir(lib.path(DOC)).unwrap();
    fs::write(lib.path(DOC), original).unwrap();
    protected(&refresh(&lib).await);
}

#[tokio::test]
async fn retries_and_exports_cannot_publish_disputed_lyrics() {
    use melodico_core::{
        library::lyrics::{self, ResultKind},
        settings,
    };
    use melodico_scanner::lyrics::{export, flush, parse, retry, sidecar};
    use std::path::Path;
    for pending in [true, false] {
        let lib = setup("Song", Some(A), false).await;
        settings::save(
            &lib.db,
            &[("storage.music.lyrics", json!("album").to_string())],
        )
        .await
        .unwrap();
        let path = lib.path("Album/1.lrc");
        let text = "[00:00.01]Original";
        let revision = pending.then(|| {
            fs::write(&path, text).unwrap();
            sidecar(&lib.root, Path::new(FILE)).unwrap().revision
        });
        let source = lyrics::source(&lib.db, 1).await.unwrap();
        let replacement = serde_json::to_string(&parse("[00:00.03]Replacement")).unwrap();
        assert!(
            lyrics::store(
                &lib.db,
                1,
                &source,
                ResultKind::Found(&replacement),
                pending,
                revision.as_deref()
            )
            .await
            .unwrap()
        );
        replace(&lib, 300, "Song", Some(B));
        lib.scan().await;
        let mut state = load(&lib).await;
        protected(&state);
        assert_eq!(
            lib.count("SELECT replace_confirmed FROM track_lyrics WHERE track_id=1")
                .await,
            0
        );
        for rejected in [false, true] {
            if rejected {
                state.different_recording(0, 0);
                save(&lib, &state).await;
                assert_eq!(refresh(&lib).await.issue, None);
            }
            if !pending {
                transfer_is_blocked(&lib).await;
            }
            retry(&lib.db, &lib.root).await.unwrap();
            assert!(!flush(&lib.db, &lib.root, 1).await.unwrap());
            assert!(!export(&lib.db, &lib.root, 1).await.unwrap());
            assert_eq!(
                fs::read_to_string(&path).ok().as_deref(),
                pending.then_some(text)
            );
            assert_eq!(
                lib.count("SELECT pending FROM track_lyrics WHERE track_id=1")
                    .await,
                i64::from(pending)
            );
            assert_eq!(
                lib.count("SELECT count(*) FROM track_lyrics WHERE issue='lyrics_changed'")
                    .await,
                0
            );
        }
    }
}

async fn transfer_is_blocked(lib: &Lib) {
    use melodico_core::settings::storage::Category;
    use melodico_scanner::transfer::{self, Outcome};
    let selection = [Category::MusicLyrics];
    let estimate = transfer::preview(&lib.db, &lib.root, lib.data_dir(), &selection)
        .await
        .unwrap();
    assert_eq!(estimate[0].counts.available, 0);
    assert_eq!(estimate[0].counts.conflicts, 1);
    let items = transfer::items(lib.db.read().acquire().await.unwrap().as_mut(), &selection)
        .await
        .unwrap();
    assert_eq!(items.len(), 1);
    sqlx::query(
        "INSERT OR REPLACE INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
        VALUES(1,'lyrics',1,'io','',0,?)",
    )
    .bind(json!(selection).to_string())
    .execute(lib.db.write())
    .await
    .unwrap();
    assert_eq!(
        transfer::copy(&lib.db, &lib.root, lib.data_dir(), items[0], true)
            .await
            .unwrap(),
        Outcome::Kept
    );
    assert!(!lib.path("Album/1.lrc").exists());
}
