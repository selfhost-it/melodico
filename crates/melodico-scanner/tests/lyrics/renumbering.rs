use super::*;

const SECOND: &str = "Collection/CD1/02.flac";
const THIRD: &str = "Collection/CD1/03.flac";

async fn renumbered(instrumental: bool) -> Lib {
    let (writer, _) = earlier_version().await;
    writer.add(SECOND, 620, 2, &tags("Other", "New", "Collection"));
    writer.scan().await;
    let id = writer.id(SECOND).await;
    cache(&writer, id, (!instrumental).then_some("Second"), true).await;
    assert!(flush(&writer.db, &writer.root, id).await.unwrap());
    writer.rename(AUDIO, THIRD);
    writer.scan().await;
    writer.rename(SECOND, AUDIO);
    writer.scan().await;
    assert_eq!(writer.id(AUDIO).await, id);
    writer
}

async fn transfer(writer: &Lib) -> Lib {
    let reader = Lib::new().await;
    fs::create_dir_all(reader.path("Collection/CD1")).unwrap();
    for path in [
        DOCUMENT,
        AUDIO,
        THIRD,
        "Collection/CD1/01.lrc",
        "Collection/CD1/02.txt",
    ] {
        if writer.path(path).exists() {
            fs::copy(writer.path(path), reader.path(path)).unwrap();
        }
    }
    reader.scan().await;
    reader
}

#[tokio::test]
async fn renumbering_preserves_the_instrumental_flag_for_the_matched_recording() {
    let writer = renumbered(true).await;
    let reader = transfer(&writer).await;
    for lib in [&writer, &reader] {
        let first = lyrics::source(&lib.db, lib.id(THIRD).await).await.unwrap();
        assert!(first.body.unwrap().contains("Earlier"));
        let second = lyrics::source(&lib.db, lib.id(AUDIO).await).await.unwrap();
        assert!(second.ambiguous);
        assert!(second.instrumental);
        assert!(second.body.is_none());
        assert_eq!(second.origin.as_deref(), Some("lrclib"));
    }
}

#[tokio::test]
async fn renumbering_two_tracks_retains_distinct_explicit_lyrics_on_both_servers() {
    let writer = renumbered(false).await;
    let reader = transfer(&writer).await;
    let saved = lyrics::source(&writer.db, writer.id(AUDIO).await)
        .await
        .unwrap();
    for lib in [&writer, &reader] {
        let first = lyrics::source(&lib.db, lib.id(THIRD).await).await.unwrap();
        assert!(first.body.unwrap().contains("Earlier"));
        let id = lib.id(AUDIO).await;
        let second = lyrics::source(&lib.db, id).await.unwrap();
        assert!(second.ambiguous);
        assert!(second.body.as_ref().unwrap().contains("Second"));
        assert_eq!(
            second.preferred_path.as_deref(),
            Some("Collection/CD1/02.txt")
        );
        assert_eq!(second.updated_at, saved.updated_at);
        assert_eq!(second.origin, saved.origin);
        assert!(!export(&lib.db, &lib.root, id).await.unwrap());
        let file = lib.path(SECOND).with_extension("txt");
        fs::write(&file, "Correction").unwrap();
        lib.scan().await;
        let edited = lyrics::source(&lib.db, id).await.unwrap();
        assert!(edited.body.as_ref().unwrap().contains("Correction"));
        assert_eq!(edited.origin.as_deref(), Some("album"));
        fs::remove_file(file).unwrap();
        lib.scan().await;
        assert_eq!(lyrics::source(&lib.db, id).await.unwrap().body, edited.body);
        assert!(!lib.path(AUDIO).with_extension("txt").exists());
    }
}

#[tokio::test]
async fn a_disputed_explicit_reference_does_not_hide_an_exclusive_alternative() {
    let writer = renumbered(false).await;
    let file = writer.path(DOCUMENT);
    let mut document: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    let tracks = document["tracks"].as_array_mut().unwrap();
    let second = tracks
        .iter_mut()
        .find(|t| t["path"] == "CD1/01.flac")
        .unwrap();
    second["lyrics"]["synced"] = json!("CD1/01.lrc");
    assert_eq!(second["lyrics"]["plain"], "CD1/02.txt");
    fs::write(&file, serde_json::to_vec(&document).unwrap()).unwrap();
    let reader = transfer(&writer).await;
    let first = lyrics::source(&reader.db, reader.id(THIRD).await)
        .await
        .unwrap();
    assert!(first.body.is_none());
    let second = lyrics::source(&reader.db, reader.id(AUDIO).await)
        .await
        .unwrap();
    assert!(second.body.unwrap().contains("Second"));
    assert_eq!(
        second.preferred_path.as_deref(),
        Some("Collection/CD1/02.txt")
    );
}
