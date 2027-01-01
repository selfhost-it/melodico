mod common;
use common::{Lib, tags};
use lofty::prelude::{ItemKey, TagExt, TaggedFileExt};
use melodico_core::settings::{
    self,
    storage::{Category, Destination},
};
use melodico_scanner::artists;
use serde_json::{Value, json};
use std::fs;

const A: &str = "02712537-abce-454a-a0ff-9abcdeffedcb";
const B: &str = "92712537-abce-454a-a0ff-9abcdeffedcb";

fn add(lib: &Lib, album: &str, number: u32) {
    lib.add(
        &format!("{album}/1.flac"),
        440 + number,
        1,
        &tags("Sea", "Paper Coast", album),
    );
}
fn doc(lib: &Lib, album: &str, artist: &Value, credit: &Value) {
    let value = json!({"format":"melodico","schemaVersion":2,"type":"album","album":credit,"artist":artist});
    fs::write(lib.path(album).join("melodico.json"), value.to_string()).unwrap();
}
async fn artist(lib: &Lib, album: &str) -> i64 {
    sqlx::query_scalar("SELECT album_artist_id FROM albums WHERE title=?")
        .bind(album)
        .fetch_one(lib.db.read())
        .await
        .unwrap()
}

#[tokio::test]
async fn qualified_namesakes_never_claim_the_unqualified_album() {
    for (first, second) in [(A, B), (B, A)] {
        let lib = Lib::new().await;
        for (i, folder) in (1..).zip(["A", "B", "Unknown"]) {
            add(&lib, folder, i);
        }
        doc(&lib, "A", &json!({"id":first}), &json!({}));
        doc(&lib, "B", &json!({"id":second}), &json!({}));
        lib.scan().await;
        let a = artist(&lib, "A").await;
        let b = artist(&lib, "B").await;
        let unknown = artist(&lib, "Unknown").await;
        assert_ne!(a, b);
        assert_ne!(a, unknown);
        assert_ne!(b, unknown);
        let aligned = "SELECT count(*) FROM tracks t JOIN albums a ON a.id=t.album_id
            JOIN track_artists ta ON ta.track_id=t.id AND ta.role='primary'
            WHERE a.album_artist_id=ta.artist_id";
        assert_eq!(lib.count(aligned).await, 3);
        lib.scan().await;
        assert_eq!(unknown, artist(&lib, "Unknown").await);
        assert_eq!(lib.count(aligned).await, 3);
    }
}

#[tokio::test]
async fn same_deezer_id_with_and_without_uuid_agrees_in_both_orders() {
    for first in ["A", "B"] {
        let lib = Lib::new().await;
        for (i, album) in (1..).zip(["A", "B"]) {
            add(&lib, album, i);
            let mut profile = json!({"deezerId":{"value":900,"source":"deezer"}});
            if album == first {
                profile["id"] = json!(A);
            }
            doc(&lib, album, &profile, &json!({}));
        }
        lib.scan().await;
        assert_eq!(artist(&lib, "A").await, artist(&lib, "B").await);
        assert_eq!(
            lib.count("SELECT count(*) FROM artist_copies WHERE profile_conflict")
                .await,
            0
        );
    }
}

#[tokio::test]
async fn tag_and_partial_album_identifiers_separate_portraits_and_profile_updates() {
    for (first, second) in [(A, B), (B, A)] {
        let lib = Lib::new().await;
        for (i, (folder, mbid)) in (1..).zip([("A", first), ("B", second), ("C", first)]) {
            add(&lib, folder, i);
            if folder == "C" {
                doc(
                    &lib,
                    folder,
                    &json!({}),
                    &json!({"musicBrainzArtists":{"source":"manual","value":[mbid]}}),
                );
            } else {
                let path = lib.path(folder).join("1.flac");
                let mut audio = lofty::read_from_path(&path).unwrap();
                let tag = audio.primary_tag_mut().unwrap();
                tag.insert_text(ItemKey::MusicBrainzReleaseArtistId, mbid.into());
                tag.save_to_path(&path, lofty::config::WriteOptions::default())
                    .unwrap();
            }
        }
        lib.scan().await;
        let id = artist(&lib, "A").await;
        assert_eq!(id, artist(&lib, "C").await);
        assert_ne!(id, artist(&lib, "B").await);
        settings::save(
            &lib.db,
            &[
                Category::ArtistMetadata.setting(Destination::Album),
                Category::ArtistPhotos.setting(Destination::Album),
            ],
        )
        .await
        .unwrap();
        let mut tx = lib.db.begin_write().await.unwrap();
        sqlx::query("UPDATE artists SET deezer_artist_id=19,image_ref='19' WHERE id=?")
            .bind(id)
            .execute(&mut *tx)
            .await
            .unwrap();
        let stamp = "2025-01-03T00:00:00Z";
        artists::confirm(&mut tx, id, stamp).await.unwrap();
        artists::portraits::select(&mut tx, id, 19, "hash", stamp, None)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(
            lib.count("SELECT count(*) FROM shared_profiles p JOIN shared_portraits s USING(artist_id,uuid) WHERE s.pending AND p.pending")
                .await,
            1
        );
        artists::propagate(&lib.db, &lib.root, None, Some(id), || false)
            .await
            .unwrap();
        assert!(!lib.path("B/melodico.json").exists());
    }
}
#[path = "artist_identity/change.rs"]
mod change;

#[tokio::test]
async fn a_provider_shared_by_two_uuids_cannot_claim_a_partial_profile_in_any_order() {
    for partial in ["A", "B", "C"] {
        let lib = Lib::new().await;
        let mut ids = [A, B].into_iter();
        for (i, album) in (1..).zip(["A", "B", "C"]) {
            add(&lib, album, i);
            let mut profile = json!({"deezerId":{"value":900,"source":"deezer"}});
            if album != partial {
                profile["id"] = json!(ids.next().unwrap());
            }
            doc(&lib, album, &profile, &json!({}));
            lib.scan().await;
        }
        for _ in 0..2 {
            let mut distinct = std::collections::BTreeSet::new();
            for name in ["A", "B", "C"] {
                distinct.insert(artist(&lib, name).await);
            }
            assert_eq!(distinct.len(), 3, "partial album {partial}");
            lib.scan().await;
        }
    }
}

#[tokio::test]
async fn a_published_uuid_cannot_be_taken_over_by_a_namesake_with_the_same_mbid() {
    use melodico_scanner::{portable, sync};
    let lib = Lib::new().await;
    add(&lib, "A", 1);
    let path = lib.path("A/1.flac");
    let mut audio = lofty::read_from_path(&path).unwrap();
    let tag = audio.primary_tag_mut().unwrap();
    tag.insert_text(ItemKey::MusicBrainzReleaseArtistId, A.into());
    tag.save_to_path(&path, lofty::config::WriteOptions::default())
        .unwrap();
    lib.scan().await;
    settings::save(
        &lib.db,
        &[Category::MusicMetadata.setting(Destination::Album)],
    )
    .await
    .unwrap();
    let album = lib.count("SELECT id FROM albums WHERE title='A'").await;
    let mut tx = lib.db.begin_write().await.unwrap();
    let first = portable::current(&mut tx, album).await.unwrap();
    let uuid = first.visible["artist"]["id"].clone();
    sync::imported(&mut tx, album, first, "2024-01-03T00:00:00Z", None)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    sync::flush(&lib.db, &lib.root, album).await.unwrap();
    lib.scan().await;
    let original = artist(&lib, "A").await;
    add(&lib, "B", 2);
    doc(
        &lib,
        "B",
        &json!({"id":B,"musicBrainzArtist":{"value":A,"source":"manual"}}),
        &json!({}),
    );
    lib.scan().await;
    let current: String = sqlx::query_scalar("SELECT uuid FROM artist_profiles WHERE artist_id=?")
        .bind(original)
        .fetch_one(lib.db.read())
        .await
        .unwrap();
    assert_eq!(uuid, current);
    assert_eq!(original, artist(&lib, "A").await);
    assert_ne!(original, artist(&lib, "B").await);
}

#[tokio::test]
async fn previously_indexed_mbid_tags_are_rebound_without_a_retag() {
    let lib = Lib::new().await;
    for (i, album) in (1..).zip(["A", "B"]) {
        add(&lib, album, i);
    }
    lib.scan().await;
    assert_eq!(artist(&lib, "A").await, artist(&lib, "B").await);
    for (album, mbid) in [("A", A), ("B", B)] {
        sqlx::query("UPDATE tracks SET file_tags=json_set(file_tags,'$.musicbrainz.album_artists',json_array(?)) WHERE album_id=(SELECT id FROM albums WHERE title=?)")
            .bind(mbid).bind(album).execute(lib.db.write()).await.unwrap();
    }
    sqlx::query("INSERT INTO artist_rebind SELECT album_id FROM tracks WHERE json_extract(file_tags,'$.musicbrainz.album_artists[0]') IS NOT NULL").execute(lib.db.write()).await.unwrap();
    lib.scan().await;
    assert_ne!(artist(&lib, "A").await, artist(&lib, "B").await);
    assert_eq!(lib.count("SELECT count(*) FROM artist_rebind").await, 0);
}

#[path = "artist_identity/observations.rs"]
mod observations;
