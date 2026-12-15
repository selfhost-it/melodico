//! The colors of the library: the "ambient" variant of the dominant color of a cover,
//! dark enough for light text. See docs/images.md, "Dominant color".

/// The light text over the ambient background.
pub const TEXT: [u8; 3] = [0xF2, 0xF2, 0xF5];
/// The contrast of WCAG AA for normal text.
pub const MIN_CONTRAST: f64 = 4.5;

/// `color` darkened just enough that [`TEXT`] over it has a contrast of at least
/// [`MIN_CONTRAST`]; a color dark enough stays as it is.
pub fn ambient(color: [u8; 3]) -> [u8; 3] {
    for step in 0..=50u8 {
        let factor = 1.0 - f64::from(step) / 50.0;
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a channel times a factor within 0..=1"
        )]
        let darker = color.map(|c| (f64::from(c) * factor).round() as u8);
        if contrast(darker, TEXT) >= MIN_CONTRAST {
            return darker;
        }
    }
    [0, 0, 0]
}

/// The contrast ratio of WCAG 2 between two colors, from 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The relative luminance of WCAG 2.
fn luminance(color: [u8; 3]) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color[0]) + 0.7152 * linear(color[1]) + 0.0722 * linear(color[2])
}

/// `#rrggbb`.
pub fn hex(color: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2])
}

/// The color `#rrggbb`; `None` for anything else.
pub fn parse(hex: &str) -> Option<[u8; 3]> {
    let digits = hex
        .strip_prefix('#')
        .filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// The [`ambient`] variant of the color `#rrggbb`, as `#rrggbb`; `None` for anything else.
pub fn ambient_hex(color: &str) -> Option<String> {
    parse(color).map(|c| hex(ambient(c)))
}

#[cfg(test)]
mod tests;
