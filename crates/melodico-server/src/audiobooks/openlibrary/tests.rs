use super::{field, preview::valid};

#[test]
fn rejects_paths_and_wrong_record_types() {
    for invalid in [
        "OLW",
        "OL1M",
        "ol1w",
        "OL1/W",
        "OL../1W",
        "OL+1W",
        "/works/OL1W",
    ] {
        assert!(!valid(invalid, 'W'));
    }
    assert!(valid("OL1W", 'W'));
    assert!(valid("OL42M", 'M'));
    assert_eq!(field(Some("  "), "q").unwrap(), None);
    assert!(field(Some(&"è".repeat(200)), "q").is_ok());
    assert!(field(Some(&"è".repeat(201)), "q").is_err());
}
