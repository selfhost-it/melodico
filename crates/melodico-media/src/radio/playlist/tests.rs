use url::Url;

use super::{first, is_playlist};
use crate::radio::Error;

fn url(text: &str) -> Url {
    Url::parse(text).unwrap()
}

#[test]
fn playlists_are_known_by_type_or_by_extension() {
    let pls = url("http://radio.example/live.pls");
    let stream = url("http://radio.example/live");
    assert!(is_playlist(&stream, "audio/x-scpls"));
    assert!(is_playlist(&stream, "audio/x-mpegurl"));
    assert!(is_playlist(&pls, "text/plain"));
    assert!(is_playlist(&url("http://radio.example/a.M3U8"), ""));
    // Audio is audio, whatever the URL says.
    assert!(!is_playlist(&pls, "audio/mpeg"));
    assert!(!is_playlist(&stream, "application/ogg"));
    assert!(!is_playlist(&stream, "text/html"));
}

#[test]
fn the_first_stream_of_a_playlist_is_played() {
    let base = url("http://radio.example/lists/live.pls");
    let pls = "[playlist]\nNumberOfEntries=2\nFile1=http://a.example:8000/live?x=1\nTitle1=A\n\
               File2=http://b.example/live\nLength1=-1\nVersion=2\n";
    assert_eq!(
        first(Some(&base), pls),
        Ok(url("http://a.example:8000/live?x=1"))
    );
    let m3u = "#EXTM3U\n#EXTINF:-1,Radio\n\nhttps://a.example/stream?a=b\nhttp://b.example/\n";
    assert_eq!(
        first(Some(&base), m3u),
        Ok(url("https://a.example/stream?a=b"))
    );
    assert_eq!(
        first(Some(&base), "../live.mp3\r\n"),
        Ok(url("http://radio.example/live.mp3"))
    );
    // Only http and https.
    assert_eq!(
        first(
            Some(&base),
            "File1=file:///etc/passwd\nFile2=http://b.example/"
        ),
        Ok(url("http://b.example/"))
    );
}

#[test]
fn hls_and_empty_playlists_are_refused() {
    let base = url("http://radio.example/live.m3u8");
    let hls = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=128000\nchunks.m3u8\n";
    assert_eq!(first(Some(&base), hls), Err(Error::Hls));
    assert!(first(Some(&base), "[playlist]\nNumberOfEntries=0\n").is_err());
    assert!(first(Some(&base), "").is_err());
}

/// Bytes of a xorshift generator from `seed`: the same every run.
fn noise(seed: &mut u64, len: usize) -> Vec<u8> {
    (0..len)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            seed.to_le_bytes()[0]
        })
        .collect()
}

#[test]
fn a_malicious_playlist_gives_a_web_stream_or_an_error() {
    let base = url("http://radio.example/live.pls");
    for text in [
        "File1=javascript:alert(1)",
        "File1=data:audio/mpeg;base64,AAAA",
        "file:///etc/passwd",
        "ftp://radio.example/live.mp3",
        "gopher://127.0.0.1:6379/_FLUSHALL",
        "File1=\0\0\0",
        "\u{feff}[playlist]\nFile1=\u{202e}moc.elpmaxe",
    ] {
        let found = first(None, text);
        assert!(found.is_err(), "{text:?}: {found:?}");
        if let Ok(url) = first(Some(&base), text) {
            assert!(matches!(url.scheme(), "http" | "https"), "{text:?}: {url}");
        }
    }
    // A line as long as a playlist may be, and one over that limit.
    let long = format!("http://radio.example/{}", "a".repeat(super::MAX_BYTES - 30));
    assert!(first(None, &long).is_ok());
    assert!(
        crate::radio::first_stream(&format!("{long}aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")).is_err()
    );
    // Random bytes, read as a station's text: never a panic, only web streams.
    let mut seed = 0x9E37_79B9_7F4A_7C15;
    for n in 0..2000 {
        let mut bytes = noise(&mut seed, n % 300);
        if n % 3 == 0 {
            bytes = [b"File1=http://".as_slice(), &bytes].concat();
        }
        let text = String::from_utf8_lossy(&bytes);
        for url in [first(None, &text), first(Some(&base), &text)]
            .into_iter()
            .flatten()
        {
            assert!(matches!(url.scheme(), "http" | "https"), "{text:?}: {url}");
        }
    }
}
