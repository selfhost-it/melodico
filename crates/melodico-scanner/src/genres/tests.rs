use super::split;

fn genres(values: &[&str]) -> Vec<String> {
    split(&values.iter().map(|v| (*v).to_owned()).collect::<Vec<_>>())
}

#[test]
fn genres_split_on_semicolons_commas_and_slashes() {
    assert_eq!(genres(&["Rock; Pop"]), ["Rock", "Pop"]);
    assert_eq!(genres(&["Jazz, Soul"]), ["Jazz", "Soul"]);
    assert_eq!(genres(&["Electronic/Dance"]), ["Electronic", "Dance"]);
    assert_eq!(genres(&["Rock / Indie"]), ["Rock", "Indie"]);
    assert_eq!(genres(&["Rock", "Pop;Jazz"]), ["Rock", "Pop", "Jazz"]);
    assert_eq!(genres(&[" ; Rock ;; "]), ["Rock"]);
}

#[test]
fn ampersands_do_not_split_and_repeats_go() {
    assert_eq!(genres(&["R&B"]), ["R&B"]);
    assert_eq!(genres(&["Drum & Bass; Jungle"]), ["Drum & Bass", "Jungle"]);
    assert_eq!(genres(&["Rock; rock; ROCK"]), ["Rock"]);
    assert_eq!(genres(&[]), Vec::<String>::new());
}
