use super::lists;

const LIST: &str = "Encoders:
 V..... = Video
 ------
 A....D libmp3lame           libmp3lame MP3 (MPEG audio layer 3) (codec mp3)
 A....D libopusenc           Not an encoder of the profiles
 A..... opus                 Opus (codec opus)
";

#[test]
fn an_encoder_is_listed_by_its_whole_name() {
    assert!(lists(LIST, "libmp3lame"));
    assert!(!lists(LIST, "libopus"), "libopusenc and opus are others");
    assert!(!lists(LIST, "Video"));
}
