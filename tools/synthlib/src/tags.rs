//! Tags written with lofty: a file holds exactly the catalog's tags, in its format's main tag type.

use std::io;
use std::path::Path;

use lofty::ape::ApeTag;
use lofty::config::WriteOptions;
use lofty::id3::v2::Id3v2Tag;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use lofty::tag::{ItemValue, Tag, TagItem, TagType};

use crate::catalog::Tags;

/// Replaces every tag of `path` with `tags` and the embedded JPEG `cover`.
pub fn write(path: &Path, tags: &Tags, cover: Option<Vec<u8>>) -> io::Result<()> {
    let file = lofty::read_from_path(path).map_err(|e| failed(path, e))?;
    // Encoders add their own tags (ffmpeg writes its version): remove every one.
    for tag_type in file.tags().iter().map(Tag::tag_type) {
        tag_type
            .remove_from_path(path, WriteOptions::default())
            .map_err(|e| failed(path, e))?;
    }
    let items = items(tags);
    if items.is_empty() && cover.is_none() {
        return Ok(());
    }
    let mut tag = Tag::new(file.primary_tag_type());
    for (key, value) in items {
        if !tag.push(TagItem::new(key, ItemValue::Text(value))) {
            return Err(io::Error::other(format!(
                "{}: {:?} cannot hold {key:?}",
                path.display(),
                tag.tag_type()
            )));
        }
    }
    if let Some(data) = cover {
        tag.push_picture(
            Picture::unchecked(data)
                .pic_type(PictureType::CoverFront)
                .mime_type(MimeType::Jpeg)
                .build(),
        );
    }
    let options = WriteOptions::default();
    let saved = match tag.tag_type() {
        // The generic writer keeps one value per APE key and drops pictures; the APE conversion keeps both.
        TagType::Ape => ApeTag::from(tag).save_to_path(path, options),
        TagType::Id3v2 => sorted(Id3v2Tag::from(tag)).save_to_path(path, options),
        _ => tag.save_to_path(path, options),
    };
    saved.map_err(|e| failed(path, e))
}

/// The generic conversion to `ID3v2` goes through a hash set, so frames come out in a random
/// order; any fixed order makes the same tags give the same bytes.
fn sorted(tag: Id3v2Tag) -> Id3v2Tag {
    let mut frames: Vec<_> = tag.into_iter().collect();
    frames.sort_by_cached_key(|frame| format!("{frame:?}"));
    let mut sorted = Id3v2Tag::new();
    for frame in frames {
        sorted.insert(frame);
    }
    sorted
}

fn failed(path: &Path, error: impl std::fmt::Display) -> io::Error {
    io::Error::other(format!("{}: {error}", path.display()))
}

/// The tag items of `tags`, in a fixed order.
fn items(tags: &Tags) -> Vec<(ItemKey, String)> {
    let texts = [
        (ItemKey::TrackTitle, &tags.title),
        (ItemKey::TrackArtist, &tags.artist),
        (ItemKey::AlbumTitle, &tags.album),
        (ItemKey::AlbumArtist, &tags.album_artist),
        (ItemKey::Genre, &tags.genre),
        (ItemKey::ReplayGainTrackGain, &tags.replaygain_track_gain),
        (ItemKey::ReplayGainTrackPeak, &tags.replaygain_track_peak),
        (ItemKey::ReplayGainAlbumGain, &tags.replaygain_album_gain),
        (ItemKey::ReplayGainAlbumPeak, &tags.replaygain_album_peak),
        (ItemKey::R128TrackGain, &tags.r128_track_gain),
        (ItemKey::R128AlbumGain, &tags.r128_album_gain),
    ];
    let numbers = [
        (ItemKey::TrackNumber, tags.track),
        (ItemKey::TrackTotal, tags.track_total),
        (ItemKey::DiscNumber, tags.disc),
        (ItemKey::DiscTotal, tags.disc_total),
        (ItemKey::RecordingDate, tags.year),
    ];
    let mut items: Vec<_> = texts
        .into_iter()
        .filter_map(|(key, value)| Some((key, value.clone()?)))
        .collect();
    items.extend(
        numbers
            .into_iter()
            .filter_map(|(key, value)| Some((key, value?.to_string()))),
    );
    items.extend(
        tags.artists
            .iter()
            .flatten()
            .map(|artist| (ItemKey::TrackArtists, artist.clone())),
    );
    if tags.compilation == Some(true) {
        items.push((ItemKey::FlagCompilation, "1".to_owned()));
    }
    items
}
