use super::{BARS, KEY, bars};

#[tokio::test]
async fn levels_use_rms_across_frames_and_silence_is_zero() {
    // At a common peak the half-silent bar has 1/sqrt(2) of the RMS.
    let metadata = ["0", "0", "0", "-inf", "-6.02", "-6.02", "-inf", "-inf"]
        .map(|v| format!("{KEY}{v}"))
        .join("\n");
    let values = bars(metadata.as_bytes(), 2).await.unwrap();
    assert_eq!(&values[..4], &[100, 71, 50, 0]);
    assert_eq!(
        bars(format!("{KEY}-inf").as_bytes(), 1).await,
        Some([0; BARS])
    );
    for bad in ["missing", "NaN", "inf"] {
        assert_eq!(bars(format!("{KEY}{bad}").as_bytes(), 1).await, None);
    }
    assert_eq!(bars(&b""[..], 1).await, None);
}
