//! Only a change to the original file tags or file availability can change a diagnosis.
mod common;

use common::{Lib, tags};
use melodico_core::library::health::HealthQuery;
use melodico_core::library::incomplete::{self, IncompletePage};
use melodico_scanner::{Scope, scan_with};

async fn inspect(lib: &Lib) -> IncompletePage {
    incomplete::page(&lib.db, &HealthQuery::default())
        .await
        .unwrap()
}

async fn rescan(lib: &Lib) {
    let scope = Scope::partial(["Set".to_owned()]);
    scan_with(&lib.db, &lib.events, &lib.root, &scope, None, &())
        .await
        .unwrap();
    assert_eq!(lib.count("SELECT count(*) FROM albums").await, 1);
    assert_eq!(lib.count("SELECT count(*) FROM artists").await, 1);
}

#[tokio::test]
async fn a_new_tag_or_returning_track_updates_one_existing_album() {
    let lib = Lib::new().await;
    let tagged = |n| {
        let mut t = tags(&format!("Song {n}"), "Artist", "Set");
        t.track = Some(n);
        t.track_total = Some(3);
        t
    };
    for n in [1, 3] {
        lib.add(&format!("Set/{n}.flac"), 300 + n * 10, 1, &tagged(n));
    }
    lib.scan().await;
    let report = inspect(&lib).await;
    assert_eq!(report.total, 1);
    let album = &report.items[0];
    assert_eq!(album.gaps[0].first, 2);
    lib.exec("UPDATE tracks SET track_no=2,disc_no=9 WHERE track_no=3")
        .await;
    assert_eq!(inspect(&lib).await.items[0].signature, album.signature);
    assert!(
        incomplete::accept(&lib.db, album.id, &album.signature)
            .await
            .unwrap()
    );
    rescan(&lib).await;
    assert_eq!(inspect(&lib).await.total, 0);
    lib.retag("Set/3.flac", &tagged(2));
    rescan(&lib).await;
    assert_eq!(inspect(&lib).await.items[0].gaps[0].first, 3);
    lib.add("Set/restored.flac", 480, 1, &tagged(3));
    rescan(&lib).await;
    assert_eq!(inspect(&lib).await.total, 0);
}
