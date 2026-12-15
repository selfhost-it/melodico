use super::{TEXT, ambient, ambient_hex, contrast, hex, parse};

#[test]
fn the_ambient_variant_holds_light_text() {
    for r in (0..=255).step_by(15) {
        for g in (0..=255).step_by(15) {
            for b in (0..=255).step_by(15) {
                let color = [r, g, b].map(|c: u32| u8::try_from(c).unwrap());
                let dark = ambient(color);
                assert!(contrast(dark, TEXT) >= 4.5, "{color:?} gave {dark:?}");
                assert!(dark.iter().zip(color).all(|(d, c)| *d <= c));
            }
        }
    }
    // A dark color stays as it is.
    assert_eq!(ambient([20, 30, 60]), [20, 30, 60]);
}

#[test]
fn the_contrast_follows_wcag() {
    assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 1e-9);
    assert!((contrast([118, 118, 118], [255, 255, 255]) - 4.54).abs() < 0.01);
}

#[test]
fn a_color_writes_as_hex() {
    assert_eq!(hex([255, 8, 160]), "#ff08a0");
}

#[test]
fn a_hex_color_parses_and_gets_its_ambient_variant() {
    assert_eq!(parse("#ff08a0"), Some([255, 8, 160]));
    for bad in [
        "ff08a0", "#ff08a", "#ff08a0f", "#gg0000", "#+f0000", "#ffé00",
    ] {
        assert_eq!(parse(bad), None, "{bad}");
    }
    let light = ambient_hex("#e0e0e0").unwrap();
    assert!(contrast(parse(&light).unwrap(), TEXT) >= 4.5, "{light}");
    assert_eq!(ambient_hex("#14203c").as_deref(), Some("#14203c"));
    assert_eq!(ambient_hex("red"), None);
}
