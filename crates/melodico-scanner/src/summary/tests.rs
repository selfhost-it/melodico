use super::{AlbumArtist, Credit, Format, album_artist, format_summary, most_frequent};

const fn lossless(codec: &'static str, depth: i64, rate: i64) -> Format<'static> {
    Format {
        codec,
        container: codec,
        bit_depth: Some(depth),
        sample_rate: Some(rate),
        bitrate: Some(1000),
    }
}

const fn lossy(codec: &'static str, container: &'static str, bitrate: i64) -> Format<'static> {
    Format {
        codec,
        container,
        bit_depth: None,
        sample_rate: Some(44_100),
        bitrate: Some(bitrate),
    }
}

#[test]
fn the_most_frequent_value_wins_and_the_first_on_a_tie() {
    assert_eq!(most_frequent(["a", "b", "b"]), Some("b"));
    assert_eq!(most_frequent(["a", "b", "b", "a"]), Some("a"));
    assert_eq!(most_frequent(Vec::<i64>::new()), None);
}

#[test]
fn one_format_is_named_and_several_are_mixed() {
    let flac = lossless("flac", 24, 96_000);
    assert_eq!(format_summary(&[flac, flac]).unwrap(), "FLAC 24/96");
    assert_eq!(
        format_summary(&[lossless("flac", 16, 44_100)]).unwrap(),
        "FLAC 16/44.1"
    );
    assert_eq!(
        format_summary(&[lossless("alac", 24, 88_200)]).unwrap(),
        "ALAC 24/88.2"
    );
    let mut aiff = lossless("pcm", 16, 44_100);
    aiff.container = "aiff";
    assert_eq!(format_summary(&[aiff]).unwrap(), "AIFF 16/44.1");
    let mut ape = lossless("ape", 16, 44_100);
    ape.bit_depth = None;
    assert_eq!(format_summary(&[ape]).unwrap(), "APE");
    assert_eq!(
        format_summary(&[lossy("mp3", "mp3", 320), lossy("mp3", "mp3", 320)]).unwrap(),
        "MP3 320"
    );
    // VBR: the mean bitrate.
    assert_eq!(
        format_summary(&[lossy("mp3", "mp3", 250), lossy("mp3", "mp3", 241)]).unwrap(),
        "MP3 245"
    );
    assert_eq!(
        format_summary(&[flac, lossless("flac", 16, 44_100)]).unwrap(),
        "mixed"
    );
    assert_eq!(
        format_summary(&[lossy("aac", "mp4", 256), lossy("aac", "aac", 256)]).unwrap(),
        "mixed"
    );
    assert_eq!(format_summary(&[]), None);
}

fn main(id: i64) -> Credit {
    Credit {
        main: Some(id),
        ..Credit::default()
    }
}

fn tagged(name: &str, id: i64) -> Credit {
    Credit {
        album_artist: Some(name.to_owned()),
        ..main(id)
    }
}

#[test]
fn the_album_artist_tag_comes_first() {
    let tracks = [tagged("Lena Varo", 1), main(2), main(2)];
    assert_eq!(
        album_artist(&tracks),
        AlbumArtist::Tagged("Lena Varo".to_owned())
    );
    // The tag most tracks give, in the spelling of its first track.
    let tracks = [
        tagged("DJ Cometa", 1),
        tagged("Miro Sol", 2),
        tagged("dj  cometa", 3),
    ];
    assert_eq!(
        album_artist(&tracks),
        AlbumArtist::Tagged("DJ Cometa".to_owned())
    );
    // Split as ARTIST is; AC/DC stays whole.
    let tracks = [tagged("Lena Varo feat. Ada Neri", 1)];
    assert_eq!(
        album_artist(&tracks),
        AlbumArtist::Tagged("Lena Varo".to_owned())
    );
    let tracks = [tagged("AC/DC", 1)];
    assert_eq!(
        album_artist(&tracks),
        AlbumArtist::Tagged("AC/DC".to_owned())
    );
    // A compilation with the tag.
    let mut track = tagged("DJ Cometa", 1);
    track.compilation = true;
    assert_eq!(
        album_artist(&[track]),
        AlbumArtist::Tagged("DJ Cometa".to_owned())
    );
}

#[test]
fn without_the_tag_an_artist_with_half_of_the_tracks_wins() {
    assert_eq!(
        album_artist(&[main(1), main(1), main(2)]),
        AlbumArtist::Main(1)
    );
    // Exactly half: the artist wins.
    assert_eq!(
        album_artist(&[main(1), main(1), main(2), main(3)]),
        AlbumArtist::Main(1)
    );
    assert_eq!(album_artist(&[main(2), main(1)]), AlbumArtist::Main(2));
    // Less than half.
    assert_eq!(
        album_artist(&[main(1), main(2), main(3)]),
        AlbumArtist::Various
    );
    let untagged = Credit::default();
    assert_eq!(
        album_artist(&[main(1), untagged.clone(), untagged]),
        AlbumArtist::Various
    );
}

#[test]
fn a_compilation_or_an_album_without_artists_is_various_artists() {
    let mut track = main(1);
    track.compilation = true;
    assert_eq!(
        album_artist(&[track, main(1), main(2)]),
        AlbumArtist::Various
    );
    assert_eq!(album_artist(&[Credit::default()]), AlbumArtist::Various);
    assert_eq!(album_artist(&[]), AlbumArtist::Various);
}
