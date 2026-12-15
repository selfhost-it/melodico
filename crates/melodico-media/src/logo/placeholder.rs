//! The logo of a station without one: its initials on a color of the Radio page.

/// Background and text colors of the placeholders, as in the Radio page.
const COLORS: [(&str, &str); 6] = [
    ("#0B3954", "#BFD7EA"),
    ("#264653", "#E9C46A"),
    ("#2B193D", "#FF6F59"),
    ("#7A1E2C", "#F6BD60"),
    ("#0F2E2A", "#7BD389"),
    ("#1F3A5F", "#F2C14E"),
];

/// An SVG image of 128 by 128 with the initials of the first two words of `name`, on a color that
/// depends on the name. Initials are letters or digits only, so the SVG needs no escaping.
pub fn placeholder(name: &str) -> String {
    let mut initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if initials.is_empty() {
        initials.push('?');
    }
    let hash = name.bytes().fold(0_u32, |hash, byte| {
        hash.wrapping_mul(31).wrapping_add(u32::from(byte))
    });
    let (background, color) = COLORS[usize::try_from(hash).unwrap_or_default() % COLORS.len()];
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><rect width="128" height="128" fill="{background}"/><text x="64" y="64" dy=".35em" text-anchor="middle" font-family="'Bricolage Grotesque', Inter, sans-serif" font-size="48" font-weight="700" fill="{color}">{initials}</text></svg>"#
    )
}
