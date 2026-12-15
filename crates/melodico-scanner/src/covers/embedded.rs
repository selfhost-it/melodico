//! The picture embedded in a track.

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
    guarded(|| Ok(picture(path))).ok().flatten()
}

fn picture(path: &Path) -> Option<Vec<u8>> {
    let file = lofty::read_from_path(path).ok()?;
    let tag = file.primary_tag().or_else(|| file.first_tag());
    let picture = tag.and_then(|tag| {
        tag.get_picture_type(PictureType::CoverFront)
            .or_else(|| tag.pictures().first())
            .map(|p| p.data().to_vec())
    });
    picture
        .or_else(|| ape_picture(path, file.file_type()))
        .filter(|data| !data.is_empty() && u64::try_from(data.len()).is_ok_and(|n| n <= MAX_BYTES))
}

/// The picture of the APE tag of an APE or `WavPack` file, which lofty's generic tag leaves out:
/// the item `Cover Art (Front)`, else the first `Cover Art (…)`. Its value is a file name, a zero
/// byte, then the image.
fn ape_picture(path: &Path, file_type: lofty::file::FileType) -> Option<Vec<u8>> {
    let ape = ape_tag(path, file_type)?;
    let binary = |item: &lofty::ape::ApeItem| match item.value() {
        ItemValue::Binary(data) => Some(data.clone()),
        _ => None,
    };
    let items: Vec<_> = ape.into_iter().collect();
    let item = items
        .iter()
        .find(|item| item.key().eq_ignore_ascii_case("Cover Art (Front)"))
        .or_else(|| {
            items
                .iter()
                .find(|item| item.key().starts_with("Cover Art ("))
        })?;
    let data = binary(item)?;
    let start = data.iter().position(|b| *b == 0)? + 1;
    Some(data[start..].to_vec())
}
