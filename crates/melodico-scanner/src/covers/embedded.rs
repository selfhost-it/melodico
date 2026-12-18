//! The picture embedded in a track.

use std::fs::File;
use std::path::Path;

use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::ItemValue;

use super::MAX_BYTES;
use crate::tags::{ape_tag, guarded};

/// The picture embedded in the file at `path`: the front cover, else the first picture; `None`
/// without one, with one larger than [`MAX_BYTES`], or when the file cannot be read, also when it
/// makes the reader panic (`crate::tags::read`).
pub fn embedded(path: &Path) -> Option<Vec<u8>> {
    embedded_from(File::open(path).ok()?)
}

/// Like [`embedded`], using the same open file for both the generic and APE readers.
pub fn embedded_from(mut file: File) -> Option<Vec<u8>> {
    guarded(|| Ok(picture(&mut file))).ok().flatten()
}

fn picture(file: &mut File) -> Option<Vec<u8>> {
    let tags = lofty::read_from(file).ok()?;
    let tag = tags.primary_tag().or_else(|| tags.first_tag());
    let picture = tag.and_then(|tag| {
        tag.get_picture_type(PictureType::CoverFront)
            .or_else(|| tag.pictures().first())
            .and_then(|p| copy_picture(p.data()))
    });
    picture.or_else(|| ape_picture(file, tags.file_type()))
}

fn copy_picture(data: &[u8]) -> Option<Vec<u8>> {
    (!data.is_empty() && data.len() as u64 <= MAX_BYTES).then(|| data.to_vec())
}

/// The picture of the APE tag of an APE or `WavPack` file, which lofty's generic tag leaves out:
/// the item `Cover Art (Front)`, else the first `Cover Art (…)`. Its value is a file name, a zero
/// byte, then the image.
fn ape_picture(file: &mut File, file_type: lofty::file::FileType) -> Option<Vec<u8>> {
    let ape = ape_tag(file, file_type)?;
    let item = ape.get("Cover Art (Front)").or_else(|| {
        (&ape)
            .into_iter()
            .find(|item| item.key().starts_with("Cover Art ("))
    })?;
    let ItemValue::Binary(data) = item.value() else {
        return None;
    };
    let start = data.iter().position(|b| *b == 0)? + 1;
    copy_picture(&data[start..])
}
