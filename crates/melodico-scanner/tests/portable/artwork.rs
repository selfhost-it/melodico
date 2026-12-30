use super::*;
use melodico_scanner::{Scope, covers, scan_with};

#[tokio::test]
async fn a_portable_image_is_checked_without_following_links_or_touching_audio() {
    use std::os::unix::fs::symlink;
    let lib = Lib::new().await;
    lib.add("Set/song.flac", 300, 2, &tagged());
    let mut doc = document(json!({}), json!([]));
    doc["cover"] = json!({"path":"custom.jpg","updatedAt":"2025-01-02T03:04:05Z"});
    write(&lib, "Set", &doc);
    let chosen = lib.path("Set/custom.jpg");
    let other = lib.path("Set/folder.jpg");
    let fallback = lib.path("Set/cover.jpg");
    fs::write(&fallback, b"invalid").unwrap();
    synthlib::image::write("#123456", &other).unwrap();
    synthlib::image::write("#654321", &chosen).unwrap();
    let hash = |path| Some(covers::hash(&fs::read(path).unwrap()));
    lib.scan().await;
    let id = lib.count("SELECT id FROM albums").await;
    let artwork = || async { covers::album(&lib.db, id).await.unwrap().unwrap().hash };
    assert_eq!(artwork().await, hash(&chosen));
    fs::remove_file(&chosen).unwrap();
    let scope = Scope::partial(["Set/custom.jpg".into()]);
    let rescan = || async {
        let report = scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        assert_eq!(report.changed, 0);
    };
    rescan().await;
    assert_eq!(artwork().await, hash(&other));
    synthlib::image::write("#0a0b0c", &other).unwrap();
    rescan().await;
    assert_eq!(artwork().await, hash(&other));
    let outside = lib.path("other.jpg");
    synthlib::image::write("#deadbe", &outside).unwrap();
    symlink(&outside, &chosen).unwrap();
    rescan().await;
    assert_eq!(artwork().await, hash(&other));
    assert!(covers::read(Some(&lib.root), &lib.root, "folder", "Set/custom.jpg").is_err());
    assert_eq!(state(&lib, id).await.visible["cover"], doc["cover"]);
}

#[tokio::test]
async fn nested_artwork_changes_and_deletions_revisit_the_owning_album() {
    for nested in ["art", "CD1", "art/photos"] {
        let lib = Lib::new().await;
        lib.add("Set/song.flac", 300, 2, &tagged());
        let mut doc = document(json!({}), json!([]));
        doc["cover"] = json!({"path":format!("{nested}/custom.jpg")});
        write(&lib, "Set", &doc);
        let dir = format!("Set/{nested}");
        let path = format!("{dir}/custom.jpg");
        fs::create_dir_all(lib.path(&dir)).unwrap();
        let image = lib.path(&path);
        synthlib::image::write("#123456", &image).unwrap();
        lib.scan().await;
        let id = lib.count("SELECT id FROM albums").await;
        let artwork = || async { covers::album(&lib.db, id).await.unwrap().unwrap().hash };
        let hash = || Some(covers::hash(&fs::read(&image).unwrap()));
        assert_eq!(artwork().await, hash());
        synthlib::image::write("#654321", &image).unwrap();
        let scope = Scope::partial([dir]);
        scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        assert_eq!(artwork().await, hash());
        fs::remove_file(image).unwrap();
        let scope = Scope::partial([path]);
        scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
            .await
            .unwrap();
        assert_eq!(artwork().await, None);
    }
}
