//! The picture embedded in a track.

use std::error::Error;
use std::fs::File;
use std::io;
use std::iter::successors;
use std::path::Path;

use lofty::ape::ApeTag;
use lofty::error::FileParseError;
use lofty::file::FileType;
use lofty::picture::PictureType;
use lofty::prelude::*;
use lofty::tag::ItemValue;

use super::MAX_BYTES;
use crate::tags::{ape_tag, guarded};

/// The picture embedded in the file at `path`: the front cover, else the first picture; `None`
/// without one, with one larger than [`MAX_BYTES`], or when the file cannot be read, also when it
/// makes the reader panic (`crate::tags::read`).
pub fn embedded(path: &Path) -> Option<Vec<u8>> {
    read(path).ok().flatten()
}

/// Like [`embedded`], using the same open file for both the generic and APE readers.
pub fn embedded_from(file: File) -> Option<Vec<u8>> {
    read_from(file).ok().flatten()
}

/// Like [`embedded`], with the error of the system when it is what kept the file from being read:
/// another time the file may give its picture.
pub(super) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    read_from(File::open(path)?)
}

fn read_from(mut file: File) -> io::Result<Option<Vec<u8>>> {
    guarded(|| Ok(picture(&mut file))).unwrap_or(Ok(None))
}

fn picture(file: &mut File) -> io::Result<Option<Vec<u8>>> {
    let Some(tags) = parsed(lofty::read_from(file))? else {
        return Ok(None);
    };
    let tag = tags.primary_tag().or_else(|| tags.first_tag());
    let picture = tag.and_then(|tag| {
        tag.get_picture_type(PictureType::CoverFront)
            .or_else(|| tag.pictures().first())
            .and_then(|p| copy_picture(p.data()))
    });
    if picture.is_some() {
        return Ok(picture);
    }
    ape_picture(file, tags.file_type())
}

/// What lofty `read`; the error of the system when there is one below its own, and `None` when the
/// file is not one it can parse.
fn parsed<T>(read: Result<T, FileParseError>) -> io::Result<Option<T>> {
    let e = match read {
        Ok(read) => return Ok(Some(read)),
        Err(e) => e,
    };
    let code = successors(Some(&e as &(dyn Error + 'static)), |&e| e.source())
        .find_map(|e| e.downcast_ref::<io::Error>())
        // A seek before the start of a file that is too short: the file is at fault.
        .filter(|e| e.kind() != io::ErrorKind::InvalidInput)
        .and_then(io::Error::raw_os_error);
    code.map_or(Ok(None), |code| Err(io::Error::from_raw_os_error(code)))
}

fn copy_picture(data: &[u8]) -> Option<Vec<u8>> {
    (!data.is_empty() && data.len() as u64 <= MAX_BYTES).then(|| data.to_vec())
}

/// The picture of the APE tag of an APE or `WavPack` file, which lofty's generic tag leaves out.
pub(super) fn ape_picture(file: &mut File, file_type: FileType) -> io::Result<Option<Vec<u8>>> {
    let ape = parsed(ape_tag(file, file_type))?.flatten();
    Ok(ape.as_ref().and_then(cover_art))
}

/// The item `Cover Art (Front)` of `ape`, else the first `Cover Art (…)`. Its value is a file name, a
/// zero byte, then the image.
fn cover_art(ape: &ApeTag) -> Option<Vec<u8>> {
    let item = ape.get("Cover Art (Front)").or_else(|| {
        ape.into_iter()
            .find(|item| item.key().starts_with("Cover Art ("))
    })?;
    let ItemValue::Binary(data) = item.value() else {
        return None;
    };
    let start = data.iter().position(|b| *b == 0)? + 1;
    copy_picture(&data[start..])
}
