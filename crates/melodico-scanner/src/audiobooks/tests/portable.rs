use super::*;
use crate::{book_sync, covers};
use melodico_core::{
    collection,
    db::Db,
    settings::{
        self,
        storage::{Category, Destination},
    },
};
use serde_json::json;
use std::os::unix::fs::{PermissionsExt, symlink};

async fn server(root: &Path, db: &Db) -> Jobs {
    let events = Events::default();
    let books = Some((root.to_owned(), "ffprobe".into()));
    let work = job::with_audiobooks(db.clone(), events.clone(), None, books);
    Jobs::new(db.clone(), events, [(KIND, work)]).await.unwrap()
}

async fn snapshot(db: &Db, title: &str) -> (i64, book_sync::State) {
    let id =
        sqlx::query_scalar("SELECT id FROM audiobooks WHERE title=? AND missing_since IS NULL")
            .bind(title)
            .fetch_one(db.read())
            .await
            .unwrap();
    let doc = book_sync::load(db.read().acquire().await.unwrap().as_mut(), id)
        .await
        .unwrap()
        .unwrap();
    (id, doc)
}

const LIGHT: &str = "Northern Tales 2";
const ROAD: &str = "The Open Road";

#[tokio::test]
async fn read_only_recovery_preserves_book_scopes_chapters_and_personal_state() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("books");
    synthlib::audiobooks::build(&root).unwrap();
    let (_data, db) = temp_db().await;
    let jobs = server(&root, &db).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    let (_, one) = snapshot(&db, "The Lighthouse").await;
    let (_, many) = snapshot(&db, ROAD).await;
    let personal = || {
        sqlx::query_scalar::<_,String>("SELECT json_array(p.position_ms,p.updated_at,p.finished,m.note,m.position_ms,f.book_id)
       FROM audiobook_progress p JOIN audiobook_bookmarks m ON m.book_id=p.book_id
       JOIN audiobook_favorites f ON f.book_id=p.book_id").fetch_one(db.read())
    };
    sqlx::raw_sql("INSERT INTO users (id,username,display_name) VALUES(1,'private','Private');
        INSERT INTO audiobook_progress(user_id,book_id,position_ms,chapter_idx,updated_at,finished) VALUES(1,(SELECT id FROM audiobooks WHERE title='The Lighthouse'),23500,23,350,1);
        INSERT INTO audiobook_bookmarks(user_id,book_id,position_ms,chapter_idx,note) VALUES(1,(SELECT id FROM audiobooks WHERE title='The Lighthouse'),100,0,'Private note');
        INSERT INTO audiobook_favorites(user_id,book_id) VALUES(1,(SELECT id FROM audiobooks WHERE title='The Lighthouse'));")
        .execute(db.write()).await.unwrap();
    let before = personal().await.unwrap();
    let mut doc = one.visible;
    doc["audiobook"]["title"] = json!({"source":"manual","value":"First"});
    doc["audiobook"]["openLibraryEdition"] = json!({"source":"openlibrary","value":"OL123M"});
    doc["audiobook"]["openLibraryWork"] = json!({"source":"openlibrary","value":"OL123W"});
    doc["audiobook"]["authors"] = json!({"source":"manual","value":["A","B"]});
    doc["files"][0]["chapters"][3]["title"] = json!({"source":"manual","value":"New marker"});
    doc["cover"] = json!({"path":"custom.jpg","updatedAt":"2026-03-06T10:00:00Z"});
    let bytes = collection::encode_audiobook(&doc).unwrap();
    let serialized = String::from_utf8(bytes.clone()).unwrap();
    for token in [
        "Private", "/home/", "book_id", "position", "bookmark", "favorite", ROAD,
    ] {
        assert!(!serialized.contains(token), "{token}");
    }
    let picture = root.join(LIGHT).join("custom.jpg");
    synthlib::image::write("#1199cc", &picture).unwrap();
    let photo = covers::hash_file(&picture).unwrap();
    let target = root.join(LIGHT).join(collection::FILE_NAME);
    fs::write(&target, &bytes).unwrap();
    let mut multi = many.visible;
    multi["audiobook"]["title"] = json!({"source":"manual","value":"Second"});
    for file in multi["files"].as_array_mut().unwrap() {
        file.as_object_mut().unwrap().remove("chapters");
    }
    multi["files"].as_array_mut().unwrap().reverse();
    let multi_path = root.join(ROAD).join(collection::FILE_NAME);
    fs::write(&multi_path, collection::encode_audiobook(&multi).unwrap()).unwrap();
    fs::rename(
        root.join(ROAD).join("02.mp3"),
        root.join(ROAD).join("renamed.mp3"),
    )
    .unwrap();
    for folder in [LIGHT, ROAD] {
        fs::set_permissions(root.join(folder), fs::Permissions::from_mode(0o555)).unwrap();
    }
    let (_fresh, empty) = temp_db().await;
    let restored = server(&root, &empty).await;
    for (db, job) in [(&db, &jobs), (&empty, &restored)] {
        assert_eq!(finished(db, job).await, "done");
        let (first, state) = snapshot(db, "First").await;
        assert_eq!(state.visible, doc);
        let b = melodico_core::audiobooks::detail(db, 1, first)
            .await
            .unwrap();
        assert_eq!(b.publication.unwrap().edition_id.as_deref(), Some("OL123M"));
        assert_eq!(b.book.authors, ["A", "B"]);
        assert_eq!(b.book.narrators, ["Mia Vale"]);
        assert_eq!(b.book.cover_hash.as_deref(), Some(photo.as_str()));
        assert_eq!(b.chapters[3].title, "New marker");
        assert_eq!(b.chapters[3].file_offset_ms, 3000);
        let (second, _) = snapshot(db, "Second").await;
        let b = melodico_core::audiobooks::detail(db, 1, second)
            .await
            .unwrap();
        assert_eq!(b.files[0].name, "renamed.mp3");
        assert_eq!(b.chapters[1].file_offset_ms, 0);
        assert_eq!(b.chapters[1].start_ms, b.files[0].duration_ms);
    }
    assert_eq!(personal().await.unwrap(), before);
    assert_eq!(fs::read(&target).unwrap(), bytes);
    for folder in [LIGHT, ROAD] {
        fs::set_permissions(root.join(folder), fs::Permissions::from_mode(0o755)).unwrap();
    }
    doc["files"][0]["chapters"][0]["private"] = json!("secret");
    doc["audiobook"]["title"]["value"] = json!("Rejected");
    fs::write(&target, doc.to_string()).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let (_, state) = snapshot(&db, "First").await;
    assert!(
        state
            .detail
            .unwrap()
            .contains("/files/0/chapters/0/private")
    );
    assert_eq!(personal().await.unwrap(), before);
    check_last_cover(&db, &jobs, &target, &photo).await;
}

async fn check_last_cover(db: &Db, jobs: &Jobs, target: &Path, photo: &str) {
    for version in [None, Some(99)] {
        if let Some(version) = version {
            let mut doc = snapshot(db, "First").await.1.file;
            doc["schemaVersion"] = json!(version);
            doc["cover"]["path"] = json!("broken.jpg");
            fs::write(target, doc.to_string()).unwrap();
            let folder = target.parent().unwrap();
            fs::rename(folder, folder.with_file_name("Moved")).unwrap();
            assert_eq!(finished(db, jobs).await, "done");
        }
        let (id, state) = snapshot(db, "First").await;
        assert_eq!(
            state.issue.as_deref(),
            Some(if version.is_some() {
                "future"
            } else {
                "invalid"
            })
        );
        let detail = melodico_core::audiobooks::detail(db, 1, id).await.unwrap();
        assert_eq!(detail.book.cover_hash.as_deref(), Some(photo));
    }
}

#[tokio::test]
async fn rename_repairs_only_verified_matches_and_never_follows_a_document_link() {
    let root = tempfile::tempdir().unwrap();
    let (_data, db) = temp_db().await;
    synthlib::audiobooks::build(root.path()).unwrap();
    let jobs = server(root.path(), &db).await;
    assert_eq!(finished(&db, &jobs).await, "done");
    let (_, state) = snapshot(&db, ROAD).await;
    let path = root.path().join(ROAD);
    let doc = path.join(collection::FILE_NAME);
    let bytes = collection::encode_audiobook(&state.visible).unwrap();
    let outside = root.path().join("other.json");
    fs::write(&outside, &bytes).unwrap();
    symlink(&outside, &doc).unwrap();
    settings::save(
        &db,
        &[Category::AudiobookMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    assert_eq!(
        snapshot(&db, ROAD).await.1.issue.as_deref(),
        Some("unreadable")
    );
    fs::remove_file(&doc).unwrap();
    fs::write(&doc, &bytes).unwrap();
    fs::rename(path.join("02.mp3"), path.join("New.mp3")).unwrap();
    assert_eq!(finished(&db, &jobs).await, "done");
    let after = collection::read_audiobook(&fs::read(&doc).unwrap()).unwrap();
    assert_eq!(after["files"][2]["path"], "New.mp3");
    assert_eq!(
        after["audiobook"]["updatedAt"],
        state.visible["audiobook"]["updatedAt"]
    );
    assert_eq!(fs::read(&outside).unwrap(), bytes);
}
