use super::{Icy, title};

/// A block of metadata as a station sends it: the length byte, the text, zeros up to 16 bytes.
fn block(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(text.len().div_ceil(16) * 16, 0);
    let mut block = vec![u8::try_from(bytes.len() / 16).unwrap()];
    block.extend(bytes);
    block
}

/// Audio of `blocks` parts of `metaint` bytes, with the blocks `metas` between them; and the
/// audio alone.
fn stream(metaint: usize, metas: &[Vec<u8>]) -> (Vec<u8>, Vec<u8>) {
    let (mut wire, mut audio) = (Vec::new(), Vec::new());
    for (i, meta) in metas.iter().enumerate() {
        let part: Vec<u8> = (0..metaint)
            .map(|j| u8::try_from((i * 7 + j) % 251).unwrap())
            .collect();
        wire.extend(&part);
        audio.extend(&part);
        wire.extend(meta);
    }
    (wire, audio)
}

#[test]
fn metadata_is_taken_out_whatever_the_chunks() {
    let metas = [
        block("StreamTitle='One';StreamUrl='';"),
        vec![0],
        block("StreamTitle='One';"),
        block("StreamTitle='Two';"),
        vec![0],
    ];
    let (wire, expected) = stream(16, &metas);
    for size in [1, 2, 7, 16, 17, 33, wire.len()] {
        let mut icy = Icy::new(16);
        let (mut audio, mut titles) = (Vec::new(), Vec::new());
        for chunk in wire.chunks(size) {
            titles.extend(icy.push(chunk, &mut audio));
        }
        assert_eq!(audio, expected, "chunks of {size}");
        // The same title again is no change; one chunk with two titles gives the latest.
        let expected: &[&str] = if size == wire.len() {
            &["Two"]
        } else {
            &["One", "Two"]
        };
        assert_eq!(titles, expected, "chunks of {size}");
    }
}

#[test]
fn titles_are_read_as_stations_write_them() {
    let cases: [(&[u8], Option<&str>); 6] = [
        (
            b"StreamTitle='Artist - Song';StreamUrl='x';\0\0",
            Some("Artist - Song"),
        ),
        (b"StreamTitle='Rock 'n' Roll';", Some("Rock 'n' Roll")),
        (b"StreamTitle='No end'\0\0\0", Some("No end")),
        (b"StreamTitle='';", Some("")),
        (b"StreamTitle='Citt\xe0';", Some("Città")),
        (b"StreamUrl='http://x';", None),
    ];
    for (meta, expected) in cases {
        assert_eq!(
            title(meta).as_deref(),
            expected,
            "{}",
            String::from_utf8_lossy(meta)
        );
    }
    assert_eq!(
        title("StreamTitle='Città';".as_bytes()).as_deref(),
        Some("Città")
    );
}

#[test]
fn random_bytes_never_break_the_reader_of_metadata() {
    let mut seed: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..300 {
        let metaint = usize::try_from(next() % 64 + 1).unwrap();
        let mut icy = Icy::new(metaint);
        let (mut audio, mut sent) = (Vec::new(), 0);
        for _ in 0..20 {
            let len = usize::try_from(next() % 700).unwrap();
            let chunk: Vec<u8> = (0..len).map(|_| next().to_le_bytes()[0]).collect();
            sent += chunk.len();
            if let Some(title) = icy.push(&chunk, &mut audio) {
                // A block holds at most 255 × 16 bytes.
                assert!(title.len() <= 2 * 255 * 16, "{title:?}");
            }
        }
        assert!(audio.len() <= sent);
    }
    // A title that is not UTF-8, with control characters, is read as Latin-1.
    let meta = b"StreamTitle='\xff\x00\x1b[31mRosso';";
    assert_eq!(title(meta).as_deref(), Some("\u{ff}\0\u{1b}[31mRosso"));
}

#[test]
fn title_omission_is_distinct_from_an_unterminated_title() {
    for bytes in [
        b"StreamUrl='url';".as_slice(),
        b"StreamTitle='';",
        b"StreamTitle='Citt\xe0';",
        "StreamTitle='Città';".as_bytes(),
    ] {
        assert!(!super::malformed_title(bytes));
    }
    assert!(super::malformed_title(b"StreamTitle='unfinished"));
    assert!(super::malformed_title(b"StreamTitle="));
}
