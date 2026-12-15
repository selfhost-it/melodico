use super::{credits, norm, split, strip_feat};

/// (artists tag values, title) and the expected (main artist, guests, title shown).
type Case = (
    &'static [&'static str],
    &'static str,
    Option<&'static str>,
    &'static [&'static str],
    &'static str,
);

const CASES: &[Case] = &[
    // Names that hold what is not a separator.
    (&["AC/DC"], "Thunder", Some("AC/DC"), &[], "Thunder"),
    (
        &["Simon & Garfunkel"],
        "Cecilia",
        Some("Simon & Garfunkel"),
        &[],
        "Cecilia",
    ),
    (
        &["Earth, Wind & Fire"],
        "September",
        Some("Earth, Wind & Fire"),
        &[],
        "September",
    ),
    (&["Lena x Miro"], "Nadir", Some("Lena x Miro"), &[], "Nadir"),
    (
        &["Gatto e Volpe"],
        "Meridiano",
        Some("Gatto e Volpe"),
        &[],
        "Meridiano",
    ),
    (
        &["Salt and Pepper"],
        "Parallelo",
        Some("Salt and Pepper"),
        &[],
        "Parallelo",
    ),
    (&["Daft Punk"], "One", Some("Daft Punk"), &[], "One"),
    (&["Featurette"], "Due", Some("Featurette"), &[], "Due"),
    (&["Leftfield"], "Tre", Some("Leftfield"), &[], "Tre"),
    // The feat. words, in any case.
    (
        &["Lena Varo feat. Miro Sol"],
        "Uno",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Uno",
    ),
    (
        &["Lena Varo Feat. Miro Sol"],
        "Uno",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Uno",
    ),
    (
        &["Lena Varo feat Miro Sol"],
        "Uno",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Uno",
    ),
    (
        &["Lena Varo ft. Ada Neri"],
        "Due",
        Some("Lena Varo"),
        &["Ada Neri"],
        "Due",
    ),
    (
        &["Lena Varo FT Ada Neri"],
        "Due",
        Some("Lena Varo"),
        &["Ada Neri"],
        "Due",
    ),
    (
        &["Lena Varo featuring Miro Sol"],
        "Tre",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Tre",
    ),
    (
        &["AC/DC feat. Simon & Garfunkel"],
        "X",
        Some("AC/DC"),
        &["Simon & Garfunkel"],
        "X",
    ),
    (
        &["Nord/Sud feat. Terra, Vento & Fuoco"],
        "Polo",
        Some("Nord/Sud"),
        &["Terra, Vento & Fuoco"],
        "Polo",
    ),
    (&["A feat. B feat. C"], "X", Some("A"), &["B", "C"], "X"),
    // ; and a spaced slash.
    (
        &["Lena Varo; Miro Sol"],
        "Insieme",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Insieme",
    ),
    (
        &["Lena Varo;Miro Sol"],
        "Insieme",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Insieme",
    ),
    (
        &["Lena Varo / Miro Sol"],
        "Ponte",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Ponte",
    ),
    (&["A / B; C feat. D"], "X", Some("A"), &["B", "C", "D"], "X"),
    (&["A;;B; "], "X", Some("A"), &["B"], "X"),
    // Multi-value ARTISTS: used as it is, never split.
    (
        &["Campionario", "Eco"],
        "X",
        Some("Campionario"),
        &["Eco"],
        "X",
    ),
    (
        &["Lena Varo", "Miro Sol", "Ada Neri"],
        "Coro",
        Some("Lena Varo"),
        &["Miro Sol", "Ada Neri"],
        "Coro",
    ),
    (
        &["Run / Walk", "Eco"],
        "X",
        Some("Run / Walk"),
        &["Eco"],
        "X",
    ),
    // Guests in the title.
    (
        &["Lena Varo"],
        "Notte (feat. Ada Neri)",
        Some("Lena Varo"),
        &["Ada Neri"],
        "Notte",
    ),
    (
        &["Lena Varo"],
        "Alba [feat. Miro Sol]",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Alba",
    ),
    (
        &["Lena Varo"],
        "Alba (Ft. Miro Sol)",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Alba",
    ),
    (
        &["Lena Varo"],
        "Alba (featuring Miro Sol) (Live)",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Alba (Live)",
    ),
    (
        &["Lena Varo"],
        "Alba (Live) [feat. Miro Sol]",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Alba (Live)",
    ),
    (
        &["Lena Varo"],
        "Alba (feat. Miro Sol & Ada Neri)",
        Some("Lena Varo"),
        &["Miro Sol & Ada Neri"],
        "Alba",
    ),
    (
        &["Lena Varo"],
        "Alba (feat. Miro Sol; Ada Neri)",
        Some("Lena Varo"),
        &["Miro Sol", "Ada Neri"],
        "Alba",
    ),
    (
        &["Lena Varo feat. Miro Sol"],
        "Alba (feat. Miro Sol)",
        Some("Lena Varo"),
        &["Miro Sol"],
        "Alba",
    ),
    (
        &["Lena Varo"],
        "Alba (feat. Lena Varo)",
        Some("Lena Varo"),
        &[],
        "Alba",
    ),
    (
        &["Lena Varo"],
        "Feather (Remix)",
        Some("Lena Varo"),
        &[],
        "Feather (Remix)",
    ),
    (
        &["Lena Varo"],
        "Alba (feat. Miro Sol",
        Some("Lena Varo"),
        &[],
        "Alba (feat. Miro Sol",
    ),
    (
        &["Lena Varo"],
        "(feat. Miro Sol)",
        Some("Lena Varo"),
        &[],
        "(feat. Miro Sol)",
    ),
    (&[], "Alba (feat. Miro Sol)", None, &["Miro Sol"], "Alba"),
    (&[], "Alba", None, &[], "Alba"),
    // Spellings of one artist.
    (
        &["Lena Varo feat. lena  varo"],
        "X",
        Some("Lena Varo"),
        &[],
        "X",
    ),
    (
        &["Élodie Brûlé feat. E\u{301}lodie Bru\u{302}le\u{301}"],
        "X",
        Some("Élodie Brûlé"),
        &[],
        "X",
    ),
];

#[test]
fn every_case_gives_its_artists_and_title() {
    assert!(CASES.len() >= 30);
    for (artists, title, main, guests, shown) in CASES {
        let artists: Vec<String> = artists.iter().map(|a| (*a).to_owned()).collect();
        let got = credits(&artists, title);
        let case = format!("{artists:?} {title:?}");
        assert_eq!(got.main.as_deref(), *main, "{case}");
        assert_eq!(got.guests, *guests, "{case}");
        assert_eq!(got.title, *shown, "{case}");
    }
}

#[test]
fn norm_folds_compatibility_forms_case_and_spaces() {
    assert_eq!(norm("  AC/DC "), "ac/dc");
    assert_eq!(norm("Lena\tVaro"), "lena varo");
    assert_eq!(norm("E\u{301}lodie"), norm("Élodie"));
    // NFKC: full-width letters and ligatures are their plain forms.
    assert_eq!(norm("ＡＢＣ"), "abc");
    assert_eq!(norm("\u{fb01}re"), "fire");
}

#[test]
fn split_and_strip_alone() {
    assert_eq!(split(" ; "), Vec::<String>::new());
    assert_eq!(split("A /B"), vec!["A /B"]);
    assert_eq!(strip_feat("  Uno  "), ("Uno".to_owned(), vec![]));
}
