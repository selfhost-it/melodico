use super::*;

#[test]
fn match_original_or_alternate_names_after_normalization() {
    let author = Author {
        id: "OL1A".into(),
        name: "Åda North".into(),
        alternate_names: vec!["Éva".into()],
        aliases: vec![],
        bio: None,
        birth_date: None,
        death_date: None,
        photo_ids: vec![],
        links: vec![],
        external_ids: std::collections::BTreeMap::new(),
        fetched_at: 1,
    };
    assert!(matches("ÅDA NORTH", &author, str::to_lowercase));
    assert!(matches("éva", &author, str::to_lowercase));
    assert!(!matches("North", &author, str::to_lowercase));
}

#[test]
fn only_replace_photos_from_the_provider() {
    let photo = Image {
        reference: "OL42A".into(),
        hash: "hash".into(),
    };
    for current in [None, Some("openlibrary/photos/1.jpg")] {
        let saved = portrait(current, Some(&photo)).unwrap();
        assert_eq!(saved.reference, "openlibrary/photos/OL42A.jpg");
        assert_eq!(saved.hash, photo.hash);
    }
    assert!(portrait(Some("manual.jpg"), Some(&photo)).is_none());
    assert!(portrait(None, None).is_none());
}
