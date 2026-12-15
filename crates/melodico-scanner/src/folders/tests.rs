use super::{album_dir, disc, disc_of, title};

#[test]
fn disc_folders_and_their_numbers() {
    let cases = [
        ("CD1", Some(1)),
        ("cd 2", Some(2)),
        ("Disc 1", Some(1)),
        ("DISC_03", Some(3)),
        ("Disk-2", Some(2)),
        ("Disco 1", Some(1)),
        ("disco1", Some(1)),
        ("Disco 2 - Bonus", Some(2)),
        ("Disque 4", Some(4)),
        ("disc. 5 (Live)", Some(5)),
        ("CD0", Some(0)),
        ("CD", None),
        ("Discography", None),
        ("Disco Inferno", None),
        ("Bonus", None),
        ("2 CD", None),
        ("Récords", None),
    ];
    for (name, want) in cases {
        assert_eq!(disc(name), want, "{name}");
    }
}

#[test]
fn disc_folders_merge_into_their_parent() {
    assert_eq!(
        album_dir("Lago Nero/2019 – Due rive/CD1"),
        "Lago Nero/2019 – Due rive"
    );
    assert_eq!(album_dir("A/Disco 2 - Bonus"), "A");
    assert_eq!(album_dir("CD1"), "");
    assert_eq!(album_dir("A/B"), "A/B");
    assert_eq!(album_dir("A/CD1/Extra"), "A/CD1/Extra");
    assert_eq!(album_dir(""), "");
    assert_eq!(disc_of("A/CD2"), Some(2));
    assert_eq!(disc_of("A/CD0"), None);
    assert_eq!(disc_of("A/B"), None);
    assert_eq!(disc_of(""), None);
}

#[test]
fn folder_titles_lose_their_year() {
    let cases = [
        ("2024 – Neon Tide", "Neon Tide"),
        ("2024 - Neon Tide", "Neon Tide"),
        ("2024-Neon Tide", "Neon Tide"),
        ("2024. Neon Tide", "Neon Tide"),
        ("(2024) Neon Tide", "Neon Tide"),
        ("[2024] - Neon Tide", "Neon Tide"),
        ("2024", "2024"),
        ("2024 –", "2024 –"),
        ("1984 Revisited", "1984 Revisited"),
        ("20245 Foo", "20245 Foo"),
        ("Download", "Download"),
        ("", ""),
    ];
    for (name, want) in cases {
        assert_eq!(title(name), want, "{name}");
    }
}
