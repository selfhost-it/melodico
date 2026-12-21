use super::{gain, peak, r128};

#[test]
fn gain_accepts_common_spellings_and_checks_the_range() {
    for text in ["-7.23 dB", "-7.23", "-7,23 dB", " -7.23 DB ", "-7.23dB"] {
        assert_eq!(gain(text), Some(-7.23), "{text}");
    }
    assert_eq!(gain("+1.50 dB"), Some(1.5));
    assert_eq!(gain("-60"), Some(-60.0));
    assert_eq!(gain("+60"), Some(60.0));
    for text in [
        "abc", "NaN", "inf", "-1e9", "", "60.01", "-60.1", "1,2.3", "è",
    ] {
        assert_eq!(gain(text), None, "{text}");
    }
}

#[test]
fn peaks_are_positive_linear_amplitudes() {
    assert_eq!(peak("0.988553"), Some(0.988_553));
    assert_eq!(peak("1.2"), Some(1.2));
    assert_eq!(peak("10"), Some(10.0));
    for text in ["0", "-1", "12", "NaN", "inf", "1 dB"] {
        assert_eq!(peak(text), None, "{text}");
    }
}

#[test]
fn r128_uses_the_replay_gain_reference_before_checking_the_range() {
    assert_eq!(r128("-2304"), Some(-4.0));
    assert_eq!(r128("14080"), Some(60.0));
    assert_eq!(r128("-16640"), Some(-60.0));
    for text in ["1.5", "14081", "-16641", "65536"] {
        assert_eq!(r128(text), None, "{text}");
    }
}
