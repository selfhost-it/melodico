use std::io;

use axum::body::Bytes;
use futures_util::{StreamExt, stream};
use melodico_media::transcode::{Container, Profile};

use super::{estimate, exactly};

/// The bytes of `chunks` through [`exactly`] `length`, and whether it ended with an error.
async fn through(chunks: Vec<io::Result<&'static [u8]>>, length: u64) -> (Vec<u8>, bool) {
    let chunks = stream::iter(
        chunks
            .into_iter()
            .map(|chunk| chunk.map(Bytes::from_static)),
    );
    let mut sent = Vec::new();
    let mut out = Box::pin(exactly(chunks, length));
    while let Some(chunk) = out.next().await {
        match chunk {
            Ok(chunk) => sent.extend_from_slice(&chunk),
            Err(_) => return (sent, true),
        }
    }
    (sent, false)
}

#[tokio::test]
async fn a_transcode_is_cut_or_padded_to_its_length() {
    let longer = through(vec![Ok(b"abc"), Ok(b"def")], 4).await;
    assert_eq!(longer, (b"abcd".to_vec(), false));
    let shorter = through(vec![Ok(b"abc"), Ok(b"def")], 10).await;
    assert_eq!(shorter, (b"abcdef\0\0\0\0".to_vec(), false));
    let exact = through(vec![Ok(b"abc")], 3).await;
    assert_eq!(exact, (b"abc".to_vec(), false));
    let empty = through(vec![Ok(b"abc")], 0).await;
    assert_eq!(empty, (Vec::new(), false));
    let large = through(vec![], 200_000).await;
    assert_eq!(large.0.len(), 200_000, "padded in chunks");

    let failed = through(vec![Ok(b"ab"), Err(io::Error::other("ffmpeg failed"))], 10).await;
    assert_eq!(failed, (b"ab".to_vec(), true), "an error is not padded");
}

#[test]
fn the_length_follows_the_bit_rate_and_the_time_left() {
    assert_eq!(estimate(Profile::Mp3_320, 10_000, 0.0), Some(420_000));
    assert_eq!(estimate(Profile::Mp3_128, 540_000, 500.0), Some(648_000));
    let past_the_end = estimate(Profile::Mp3_128, 1_000, 5.0);
    assert_eq!(past_the_end, Some(0));
    let opus = Profile::Opus128(Container::Ogg);
    assert_eq!(estimate(opus, 1_500, 0.5), None);
}
