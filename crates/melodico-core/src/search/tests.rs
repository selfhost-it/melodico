use super::{Hit, Kind, Match, fold, matches, sort_key, sync};
use crate::db::Db;
use crate::db::testing::{LIBRARY, temp_db};

const NONE: [(i64, Match); 0] = [];

/// The library of `LIBRARY` and the artist "Beyoncé", folded.
async fn library() -> (tempfile::TempDir, Db) {
    let (dir, db) = temp_db().await;
    sqlx::raw_sql(LIBRARY).execute(db.write()).await.unwrap();
    sqlx::query("INSERT INTO artists (id, name, sort_name, name_norm) VALUES (3, 'Beyoncé', 'beyoncé', 'beyoncé')")
        .execute(db.write())
        .await
        .unwrap();
    fold_all(&db).await;
    (dir, db)
}

async fn fold_all(db: &Db) {
    let mut tx = db.begin_write().await.unwrap();
    sync(&mut tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// The ids `query` finds among the items of `kind`, with how each matches, by id.
async fn found(db: &Db, kind: Kind, query: &str) -> Vec<(i64, Match)> {
    let mut hits: Vec<(i64, Match)> = matches(db, kind, query)
        .await
        .unwrap()
        .into_iter()
        .map(|Hit { id, how }| (id, how))
        .collect();
    hits.sort_unstable();
    hits
}

#[tokio::test]
async fn the_bundled_sqlite_has_the_trigram_tokenizer_without_diacritics() {
    let (_dir, db) = temp_db().await;
    let version: String = sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(db.read())
        .await
        .unwrap();
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap()).collect();
    // remove_diacritics for the trigram tokenizer came with SQLite 3.45.
    assert!(parts[..2] >= [3, 45][..], "SQLite {version}");
}

#[test]
fn fold_drops_case_and_accents() {
    assert_eq!(fold("Beyoncé"), "beyonce");
    assert_eq!(fold("  ÀÉÎÕÜ   Ça  "), "aeiou ca");
    assert_eq!(fold("Ｓｉｇｕｒ Rós"), "sigur ros");
    assert_eq!(fold("İstanbul"), "istanbul");
    assert_eq!(fold(""), "");
}

#[test]
fn a_sort_key_sorts_accents_with_their_letter_and_the_rest_first() {
    assert_eq!(sort_key("Élodie Brûlé"), "elodie brule");
    assert_eq!(sort_key("東京の夜"), "#東京の夜");
    assert_eq!(sort_key("🌊 Onde"), "#🌊 onde");
    assert_eq!(sort_key("2 Cellos"), "#2 cellos");
    let mut names = [
        "Various Artists",
        "🌊 Onde",
        "Élodie Brûlé",
        "DJ Cometa",
        "Lago Nero",
    ];
    names.sort_by_key(|n| sort_key(n));
    assert_eq!(
        names,
        [
            "🌊 Onde",
            "DJ Cometa",
            "Élodie Brûlé",
            "Lago Nero",
            "Various Artists"
        ]
    );
}

#[tokio::test]
async fn a_query_without_accents_finds_a_name_with_them_and_back() {
    let (_dir, db) = library().await;
    for query in ["beyonce", "BEYONCÉ", "Beyoncé", "  beyonce "] {
        assert_eq!(
            found(&db, Kind::Artist, query).await,
            [(3, Match::Exact)],
            "{query}"
        );
    }
    assert_eq!(
        found(&db, Kind::Artist, "ncé").await,
        [(3, Match::Substring)]
    );
    assert_eq!(
        found(&db, Kind::Artist, "beyon").await,
        [(3, Match::Prefix)]
    );
}

#[tokio::test]
async fn a_name_with_compatibility_forms_or_odd_spaces_is_found_as_written_and_folded() {
    let (_dir, db) = library().await;
    sqlx::raw_sql(
        "UPDATE tracks SET title = 'E=MC²' WHERE id = 1;
         UPDATE tracks SET title = 'Two  Words	Here' WHERE id = 2;
         UPDATE artists SET name = 'Ｓｉｇｕｒ Rós' WHERE id = 2;",
    )
    .execute(db.write())
    .await
    .unwrap();
    fold_all(&db).await;
    for query in ["E=MC²", "e=mc2", "=MC²"] {
        let how = if query == "=MC²" {
            Match::Substring
        } else {
            Match::Exact
        };
        assert_eq!(found(&db, Kind::Track, query).await, [(1, how)], "{query}");
    }
    for query in ["Two  Words	Here", "two words here", "words here"] {
        let how = if query == "words here" {
            Match::Substring
        } else {
            Match::Exact
        };
        assert_eq!(found(&db, Kind::Track, query).await, [(2, how)], "{query}");
    }
    for query in ["sigur", "Ｓｉｇｕｒ", "gur ros"] {
        let how = if query == "gur ros" {
            Match::Substring
        } else {
            Match::Prefix
        };
        assert_eq!(found(&db, Kind::Artist, query).await, [(2, how)], "{query}");
    }
}

#[tokio::test]
async fn a_query_finds_a_substring_of_its_kind_only() {
    let (_dir, db) = library().await;
    // "Artist" and "Album" hold "a", but only the album "Album" and the artist "Artist" hold "lbu".
    assert_eq!(
        found(&db, Kind::Album, "lbu").await,
        [(1, Match::Substring)]
    );
    assert_eq!(found(&db, Kind::Artist, "lbu").await, NONE);
    assert_eq!(found(&db, Kind::Track, "lbu").await, NONE);
    assert_eq!(found(&db, Kind::Track, "TWO").await, [(2, Match::Exact)]);
    // The column `kind` is not searched: no title holds "track".
    assert_eq!(found(&db, Kind::Track, "track").await, NONE);
    assert_eq!(found(&db, Kind::Track, "\"two").await, NONE);
    assert_eq!(found(&db, Kind::Track, "").await, NONE);
    assert_eq!(found(&db, Kind::Track, "   ").await, NONE);
}

#[tokio::test]
async fn a_query_of_one_or_two_characters_finds_a_prefix() {
    let (_dir, db) = library().await;
    assert_eq!(found(&db, Kind::Track, "o").await, [(1, Match::Prefix)]);
    assert_eq!(found(&db, Kind::Track, "TW").await, [(2, Match::Prefix)]);
    assert_eq!(found(&db, Kind::Artist, "bé").await, [(3, Match::Prefix)]);
    assert_eq!(found(&db, Kind::Artist, "gu").await, [(2, Match::Prefix)]);
    // Not in the middle of a name.
    assert_eq!(found(&db, Kind::Track, "ne").await, NONE);
    // A wildcard of LIKE or GLOB is a character like any other.
    assert_eq!(found(&db, Kind::Track, "%").await, NONE);
    assert_eq!(found(&db, Kind::Track, "_").await, NONE);
}

#[tokio::test]
async fn the_index_follows_the_library() {
    let (_dir, db) = library().await;
    sqlx::raw_sql(
        "UPDATE tracks SET title = 'Été' WHERE id = 1;
         UPDATE albums SET title = 'Nuovo' WHERE id = 1;
         DELETE FROM tracks WHERE id = 2;",
    )
    .execute(db.write())
    .await
    .unwrap();
    // A changed name is found by substring at once, and by prefix once folded.
    assert_eq!(
        found(&db, Kind::Track, "ete").await,
        [(1, Match::Substring)]
    );
    assert_eq!(found(&db, Kind::Track, "et").await, NONE);
    fold_all(&db).await;
    assert_eq!(found(&db, Kind::Track, "ete").await, [(1, Match::Exact)]);
    assert_eq!(found(&db, Kind::Track, "et").await, [(1, Match::Prefix)]);
    assert_eq!(found(&db, Kind::Track, "one").await, NONE);
    assert_eq!(found(&db, Kind::Track, "two").await, NONE);
    assert_eq!(found(&db, Kind::Track, "tw").await, NONE);
    assert_eq!(found(&db, Kind::Album, "nuovo").await, [(1, Match::Exact)]);
    sqlx::query("DELETE FROM artists WHERE id = 3")
        .execute(db.write())
        .await
        .unwrap();
    assert_eq!(found(&db, Kind::Artist, "beyonce").await, NONE);
    let rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM search_items")
        .fetch_one(db.read())
        .await
        .unwrap();
    // The album, the artists "Artist" and "Guest", the track 1.
    assert_eq!(rows, 4);
}

#[tokio::test]
async fn a_short_query_reads_the_index_of_names() {
    let (_dir, db) = library().await;
    let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(
        "EXPLAIN QUERY PLAN SELECT ref_id FROM search_items
         WHERE kind = 'track' AND norm >= 'a' AND norm < 'b'",
    )
    .fetch_all(db.read())
    .await
    .unwrap();
    assert!(
        plan[0].3.contains("USING INDEX search_items_by_norm")
            || plan[0].3.contains("COVERING INDEX search_items_by_norm"),
        "{plan:?}"
    );
}
