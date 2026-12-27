//! The cover of each album, in this order: the Deezer cover the import chose; an image in
//! the album folder named `cover`, `folder` or `front`; the picture embedded in the first track;
//! none, and the web app shows a placeholder. The scan saves the source, the reference and the hash
//! of the content (`albums.cover_source`, `cover_ref`, `cover_hash`). See docs/scan.md, "Covers".

mod embedded;
mod update;

use std::fs;
use std::io::{self, Read};
use std::path::Path;

use melodico_core::color::hex;
use melodico_core::db::Db;
use melodico_media::{color, images};
use sha2::{Digest, Sha256};

pub use embedded::{embedded, embedded_from};
pub use update::update;

/// Names of a folder image, the preferred first, compared without case.
const NAMES: [&str; 3] = ["cover", "folder", "front"];
/// Extensions of a folder image, the preferred first, compared without case.
const EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
/// The largest image read: a bigger one is not a cover.
pub const MAX_BYTES: u64 = 32 << 20;

/// The cover the files give an album.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
    /// `folder`, `embedded` or `none`.
    pub source: &'static str,
    /// The image or the track, relative to the music folder.
    pub reference: Option<String>,
    /// [`hash`] of the image.
    pub hash: Option<String>,
    /// The dominant color of the image, `#rrggbb`.
    pub color: Option<String>,
}

impl Cover {
    pub const NONE: Cover = Cover {
        source: "none",
        reference: None,
        hash: None,
        color: None,
    };
}

/// The hash of an image: SHA-256, in hex. The image service keys its cache on it.
pub fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// The [`hash`] of the image at `path`, read in pieces: the image is never whole in memory.
pub fn hash_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let (mut hash, mut piece) = (Sha256::new(), vec![0; 64 << 10]);
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(hex::encode(hash.finalize())),
            n => hash.update(&piece[..n]),
        }
    }
}

/// The cover of the album in `dir`, relative to `root`, whose first present track is at the path
/// `first`: a folder image, else the picture embedded in that track, else none. True with it when the
/// system could not read the folder or one of these files: once it can, the cover may be another.
pub fn choose(root: &Path, dir: &str, first: Option<&str>) -> (Cover, bool) {
    let mut unread = false;
    // An image that is too large comes without an error of the system: it stays no cover.
    let mut failed = |e: io::Error| {
        unread |= e.raw_os_error().is_some();
        e.to_string()
    };
    let image = folder_image(&root.join(dir)).unwrap_or_else(|e| {
        // An album without present tracks may have lost its folder for good.
        if first.is_some() {
            let error = failed(e);
            tracing::warn!(path = %dir, %error, "scan: cannot read a cover");
        }
        None
    });
    if let Some(name) = image {
        let reference = if dir.is_empty() {
            name
        } else {
            format!("{dir}/{name}")
        };
        let read = read_image(&root.join(&reference)).map_err(&mut failed);
        if let Some(cover) = found("folder", &reference, read) {
            return (cover, false);
        }
    }
    let embedded = first.and_then(|path| {
        // Most tracks without a picture are fine as they are: no warning.
        let read = embedded::read(&root.join(path)).transpose()?;
        found("embedded", path, read.map_err(&mut failed))
    });
    (embedded.unwrap_or(Cover::NONE), unread)
}

/// The cover of the image `read` gave, with its dominant color; `None`, and a warning, when it
/// cannot be read or decoded, as the image service could not serve it. A Deezer import
/// makes the cover of its image with it.
pub fn found(
    source: &'static str,
    reference: &str,
    read: Result<Vec<u8>, String>,
) -> Option<Cover> {
    let decoded = read.and_then(|bytes| {
        let _permit = images::background_permit();
        let image = images::decode(&bytes).map_err(|e| e.to_string())?;
        Ok((bytes, color::dominant(&image)))
    });
    match decoded {
        Ok((bytes, dominant)) => Some(Cover {
            source,
            reference: Some(reference.to_owned()),
            hash: Some(hash(&bytes)),
            color: Some(hex(dominant)),
        }),
        Err(e) => {
            tracing::warn!(path = %reference, error = %e, "scan: cannot read a cover");
            None
        }
    }
}

fn image_rank(name: &str) -> Option<(usize, usize)> {
    let (stem, ext) = name.rsplit_once('.')?;
    let stem = NAMES.iter().position(|n| n.eq_ignore_ascii_case(stem))?;
    let ext = EXTENSIONS
        .iter()
        .position(|e| e.eq_ignore_ascii_case(ext))?;
    Some((stem, ext))
}

/// The name of the folder image in `dir`: `cover`, `folder` or `front` with the extension
/// `.jpg`, `.jpeg`, `.png` or `.webp`, in any case; the first of those lists when there are several.
/// An image the system cannot look at counts too: reading it gives the error.
pub fn folder_image(dir: &Path) -> io::Result<Option<String>> {
    let mut images = Vec::new();
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name().into_string();
        images.extend(name.ok().and_then(|name| Some((image_rank(&name)?, name))));
    }
    images.retain(|(_, name)| match fs::metadata(dir.join(name)) {
        Ok(meta) => meta.is_file(),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    });
    Ok(images.into_iter().min().map(|(_, name)| name))
}

/// The cover of an album as saved: source, reference and hash.
#[derive(Debug, PartialEq, Eq)]
pub struct Saved {
    pub source: String,
    pub reference: Option<String>,
    pub hash: Option<String>,
}

/// The cover of the album `id`; `None` without such an album.
pub async fn album(db: &Db, id: i64) -> Result<Option<Saved>, sqlx::Error> {
    sqlx::query_as!(
        Saved,
        r#"SELECT cover_source AS source, cover_ref AS reference, cover_hash AS hash
           FROM albums WHERE id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// The cover of the album of the track `id`; `None` without such a track.
pub async fn track(db: &Db, id: i64) -> Result<Option<Saved>, sqlx::Error> {
    sqlx::query_as!(
        Saved,
        r#"SELECT al.cover_source AS "source!", al.cover_ref AS "reference?",
                  al.cover_hash AS "hash?"
           FROM tracks AS t JOIN albums AS al ON al.id = t.album_id WHERE t.id = ?"#,
        id
    )
    .fetch_optional(db.read())
    .await
}

/// The image of a cover from its `source` and `reference` (`albums.cover_source`, `cover_ref`):
/// under `music_dir`, if there is one, or in `deezer_dir` (`data_dir/deezer`) for a Deezer cover.
pub fn read(
    music_dir: Option<&Path>,
    deezer_dir: &Path,
    source: &str,
    reference: &str,
) -> io::Result<Vec<u8>> {
    let missing = || io::Error::new(io::ErrorKind::NotFound, "no such cover");
    match (source, music_dir) {
        ("folder", Some(music_dir)) => read_image(&music_dir.join(reference)),
        ("embedded", Some(music_dir)) => embedded(&music_dir.join(reference)).ok_or_else(missing),
        // The Deezer album id: digits only, so the path stays in its folder.
        ("deezer", _) if !reference.is_empty() && reference.bytes().all(|b| b.is_ascii_digit()) => {
            read_image(&deezer_dir.join("covers").join(format!("{reference}.jpg")))
        }
        _ => Err(missing()),
    }
}

/// The file at `path`, at most [`MAX_BYTES`].
fn read_image(path: &Path) -> io::Result<Vec<u8>> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("larger than {MAX_BYTES} bytes"),
        ));
    }
    fs::read(path)
}

#[cfg(test)]
mod tests;
