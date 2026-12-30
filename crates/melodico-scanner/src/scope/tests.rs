use super::Scope;

fn partial(folders: &[&str]) -> Scope {
    Scope::partial(folders.iter().map(|f| (*f).to_owned()))
}

#[test]
fn a_folder_inside_another_is_left_out() {
    assert_eq!(
        partial(&["A/B", "A B", "A", "C/D/", "C/D/E", "A"]),
        Scope::Partial(vec!["A".to_owned(), "A B".to_owned(), "C/D".to_owned()])
    );
}

#[test]
fn the_music_folder_makes_a_full_scan() {
    assert_eq!(partial(&["A", ""]), Scope::Full);
    assert_eq!(partial(&["/"]), Scope::Full);
}

#[test]
fn a_scope_holds_the_paths_under_its_folders() {
    let scope = partial(&["Artist/Album"]);
    assert!(scope.contains("Artist/Album/01.flac"));
    assert!(scope.contains("Artist/Album/CD1/01.flac"));
    assert!(scope.contains("Artist/Album"));
    assert!(!scope.contains("Artist/Album 2/01.flac"));
    assert!(!scope.contains("Artist/01.flac"));
    assert!(Scope::Full.contains("Artist/01.flac"));
}

#[tokio::test]
async fn album_selection_keeps_exact_parents_and_descendants_without_siblings() {
    let (_dir, db) = melodico_core::db::testing::temp_db().await;
    sqlx::raw_sql(
        "INSERT INTO folders(id,path,name,mtime) VALUES
          (1,'A','A',0),(2,'A/Other','Other',0),(3,'B/One','One',0),
          (4,'B2','B2',0),(5,'C','C',0),(6,'D','D',0);
         INSERT INTO albums(id,folder_id,title,sort_title) SELECT id,id,name,name FROM folders;",
    )
    .execute(db.write())
    .await
    .unwrap();
    let scope = partial(&["A/artist.jpg", "B", "C", "D/cover.jpg"]);
    let ids = scope
        .album_ids(&db, |p| p.ends_with("/artist.jpg"))
        .await
        .unwrap()
        .unwrap();
    let mut ids: Vec<i64> = serde_json::from_str(&ids).unwrap();
    ids.sort_unstable();
    assert_eq!(ids, [1, 3, 5]);
    assert!(
        Scope::Full
            .album_ids(&db, |_| true)
            .await
            .unwrap()
            .is_none()
    );
}
