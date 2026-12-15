use super::{letter, sort_name};

const ARTICLES: &str = "The El La Los Las Le Les Il Lo Gli";

#[test]
fn the_indexes_skip_the_articles_and_fold_the_names() {
    for (name, sorted, letter_of) in [
        ("The Beatles", "beatles", "B"),
        ("the the", "the", "T"),
        ("The", "the", "T"),
        ("Theo Rossi", "theo rossi", "T"),
        ("Il Volo", "volo", "V"),
        ("Élodie", "elodie", "E"),
        ("50 Cent", "50 cent", "#"),
        ("¡Forward, Russia!", "¡forward, russia!", "#"),
        ("Ólafur Arnalds", "olafur arnalds", "O"),
    ] {
        assert_eq!(sort_name(name, ARTICLES), sorted, "{name}");
        assert_eq!(letter(sorted), letter_of, "{name}");
    }
    assert_eq!(
        sort_name("The Beatles", ""),
        "the beatles",
        "no article to skip"
    );
}
