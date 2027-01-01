use super::*;
use melodico_scanner::transfer::{self, Item, Outcome, Part};

async fn write_to_album(lib: &Lib) {
    settings::save(
        &lib.db,
        &[Category::ArtistPhotos.setting(Destination::Album)],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn portrait_publication_retains_only_the_profile_of_the_same_artist() {
    for transfer in [false, true] {
        let lib = Lib::new().await;
        for (number, (name, uuid)) in (1..).zip([("A", A), ("B", B)]) {
            add(&lib, name, number);
            doc(
                &lib,
                name,
                &json!({"id":uuid,"biography":{"value":name,"source":"manual"}}),
                &json!({}),
            );
        }
        lib.scan().await;
        let id = artist(&lib, "B").await;
        let album = lib.count("SELECT id FROM albums WHERE title='A'").await;
        // The album credit has changed, but neither document was rescanned.
        sqlx::query("UPDATE albums SET album_artist_id=? WHERE id=?")
            .bind(id)
            .bind(album)
            .execute(lib.db.write())
            .await
            .unwrap();
        sqlx::query("UPDATE artist_copies SET profile_conflict=1")
            .execute(lib.db.write())
            .await
            .unwrap();
        if transfer {
            change::select_new_portrait(&lib, id).await;
            write_to_album(&lib).await;
            sqlx::query("INSERT INTO collection_failures(album_id,kind,item_id,reason,revision,conflict,categories)
                VALUES(?,'artist_photos',?,'io','',0,'[\"artist_photos\"]')")
                .bind(album).bind(id).execute(lib.db.write()).await.unwrap();
            let item = Item {
                album,
                part: Part::ArtistPhoto,
                id,
            };
            assert_eq!(
                transfer::copy(&lib.db, &lib.root, lib.data_dir(), item, true)
                    .await
                    .unwrap(),
                Outcome::Written
            );
        } else {
            write_to_album(&lib).await;
            change::select_new_portrait(&lib, id).await;
        }
        assert!(!lib.path("A/artist.jpg").exists());
        assert!(
            lib.path(".melodico/artists")
                .join(B)
                .join("artist.jpg")
                .is_file()
        );
        assert_eq!(
            lib.count("SELECT count(*) FROM shared_portraits WHERE hash=managed")
                .await,
            1
        );
        assert_eq!(lib.count("SELECT count(*) FROM artist_copies c JOIN albums a ON c.album_id=a.id
            AND c.artist_id=a.album_artist_id WHERE a.title='B' AND json_extract(c.profile,'$.biography.value')='B'
            AND c.profile_conflict").await,1);
    }
}

#[tokio::test]
async fn profile_only_scan_does_not_inherit_the_former_portrait() {
    let lib = Lib::new().await;
    add(&lib, "A", 1);
    let jpg = lib.path("A/artist.jpg");
    synthlib::image::write("#a02020", &jpg).unwrap();
    doc(
        &lib,
        "A",
        &json!({"id":A,"photo":{"path":"artist.jpg","updatedAt":"2022-01-03T00:00:00Z"}}),
        &json!({}),
    );
    lib.scan().await;
    sqlx::query("UPDATE artist_copies SET managed=photo_hash,photo_conflict=1")
        .execute(lib.db.write())
        .await
        .unwrap();
    doc(
        &lib,
        "A",
        &json!({"id":B,"biography":{"value":"Another","source":"manual"}}),
        &json!({}),
    );
    let scope = melodico_scanner::Scope::partial(["A/melodico.json".into()]);
    melodico_scanner::scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    assert_eq!(lib.count("SELECT count(*) FROM artist_copies WHERE json_extract(profile,'$.id')='92712537-abce-454a-a0ff-9abcdeffedcb'
        AND photo_hash IS NULL AND managed IS NULL AND photo_updated IS NULL AND stamp IS NULL
        AND declared_date IS NULL AND NOT photo_conflict").await,1);
    assert!(jpg.is_file());
}
