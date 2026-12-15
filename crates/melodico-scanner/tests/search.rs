//! The search index after a scan: new, renamed and deleted names.

mod common;

use common::{Lib, tags};
use melodico_core::search::{Kind, matches};

const NONE: [i64; 0] = [];

/// The ids `query` finds among the items of `kind`, in order.
async fn found(lib: &Lib, kind: Kind, query: &str) -> Vec<i64> {
    let mut ids: Vec<i64> = matches(&lib.db, kind, query)
        .await
        .unwrap()
        .into_iter()
        .map(|hit| hit.id)
        .collect();
    ids.sort_unstable();
    ids
}

#[tokio::test]
async fn a_scan_brings_the_search_index_up_to_date() {
    let lib = Lib::new().await;
    lib.add(
        "Beyoncé/Lemonade/01.flac",
        440,
        1,
        &tags("Formation", "Beyoncé", "Lemonade"),
    );
    lib.add(
        "Beyoncé/Lemonade/02.flac",
        550,
        1,
        &tags("Sorry", "Beyoncé", "Lemonade"),
    );
    lib.scan().await;
    let (one, two) = (
        lib.id("Beyoncé/Lemonade/01.flac").await,
        lib.id("Beyoncé/Lemonade/02.flac").await,
    );
    assert_eq!(found(&lib, Kind::Artist, "beyonce").await.len(), 1);
    assert_eq!(found(&lib, Kind::Album, "lemon").await.len(), 1);
    assert_eq!(found(&lib, Kind::Track, "MATI").await, [one]);
    // One or two characters: the start of a name, folded by the scan.
    assert_eq!(found(&lib, Kind::Track, "so").await, [two]);
    assert_eq!(found(&lib, Kind::Artist, "B").await.len(), 1);

    lib.retag(
        "Beyoncé/Lemonade/02.flac",
        &tags("Hold Up", "Beyoncé", "Lemonade"),
    );
    lib.scan().await;
    assert_eq!(found(&lib, Kind::Track, "hold").await, [two]);
    assert_eq!(found(&lib, Kind::Track, "ho").await, [two]);
    assert_eq!(found(&lib, Kind::Track, "sorry").await, NONE);
    assert_eq!(found(&lib, Kind::Track, "so").await, NONE);
    assert_eq!(found(&lib, Kind::Track, "formation").await, [one]);
    let unfolded = lib
        .count("SELECT COUNT(*) FROM search_items WHERE norm IS NULL")
        .await;
    assert_eq!(unfolded, 0);
}
