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
