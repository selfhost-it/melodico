use super::place;

#[test]
fn a_state_becomes_a_place() {
    assert_eq!(place("Lombardia", "Italy").as_deref(), Some("Lombardia"));
    assert_eq!(place("  New   York ", "USA").as_deref(), Some("New York"));
    // Mixed case stays as written.
    assert_eq!(place("McAllen", "USA").as_deref(), Some("McAllen"));
}

#[test]
fn one_place_whatever_the_case() {
    for state in ["milano", "MILANO", " Milano"] {
        assert_eq!(place(state, "Italy").as_deref(), Some("Milano"), "{state}");
    }
    assert_eq!(
        place("reggio emilia-romagna", "Italy").as_deref(),
        Some("Reggio Emilia-Romagna")
    );
    assert_eq!(
        place("ÎLE-DE-FRANCE", "France").as_deref(),
        Some("Île-De-France")
    );
}

#[test]
fn no_place_without_a_name_or_with_the_country_only() {
    for state in ["", "   ", "-", "123"] {
        assert_eq!(place(state, "Italy"), None, "{state:?}");
    }
    assert_eq!(place("italy", "Italy"), None);
}
