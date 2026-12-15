use super::{Mode, Name, Outcome, field, genres};

/// The outcome and the result of a field of `file` and `deezer` in `mode`.
fn row(file: Option<&str>, deezer: Option<&str>, mode: Mode) -> (Outcome, Option<String>) {
    let f = field(
        Name::Label,
        file.map(str::to_owned),
        deezer.map(str::to_owned),
        mode,
    );
    (f.outcome, f.result)
}

#[test]
fn replace_takes_the_value_of_deezer() {
    let mode = Mode::Replace;
    assert_eq!(
        row(Some("A"), Some("B"), mode),
        (Outcome::Replaced, Some("B".into()))
    );
    assert_eq!(
        row(None, Some("B"), mode),
        (Outcome::Added, Some("B".into()))
    );
    assert_eq!(
        row(Some("A"), None, mode),
        (Outcome::Kept, Some("A".into()))
    );
    assert_eq!(
        row(Some("A"), Some("A"), mode),
        (Outcome::Same, Some("A".into()))
    );
    assert_eq!(row(None, None, mode), (Outcome::Same, None));
}

#[test]
fn fill_keeps_the_values_of_the_files_and_fills_the_empty_ones() {
    let mode = Mode::Fill;
    assert_eq!(
        row(Some("A"), Some("B"), mode),
        (Outcome::Kept, Some("A".into()))
    );
    assert_eq!(
        row(None, Some("B"), mode),
        (Outcome::Added, Some("B".into()))
    );
    assert_eq!(
        row(Some("A"), None, mode),
        (Outcome::Kept, Some("A".into()))
    );
    assert_eq!(
        row(Some("A"), Some("A"), mode),
        (Outcome::Same, Some("A".into()))
    );
    assert_eq!(row(None, None, mode), (Outcome::Same, None));
}

#[test]
fn blank_is_empty_and_spaces_around_do_not_count() {
    assert_eq!(
        row(Some("  "), Some("B"), Mode::Fill),
        (Outcome::Added, Some("B".into()))
    );
    assert_eq!(
        row(Some(" A "), Some("A"), Mode::Replace),
        (Outcome::Same, Some("A".into()))
    );
    let f = field(
        Name::Title,
        Some(String::new()),
        Some(" ".into()),
        Mode::Replace,
    );
    assert_eq!((f.file, f.deezer, f.outcome), (None, None, Outcome::Same));
}

#[test]
fn genres_are_sorted_and_named_once() {
    let list = |names: &[&str]| genres(names.iter().copied());
    assert_eq!(
        list(&["Rock", "jazz", "Blues", "Jazz", " "]),
        Some("Blues, jazz, Rock".into())
    );
    assert_eq!(list(&[]), None);
}
