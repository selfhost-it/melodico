//! The covers of playlists: a collage of the covers of their albums, or an image the owner
//! uploads, as a square JPEG of [`SIDE`] pixels. The image service then serves them like the covers
//! of albums. See docs/playlists.md, "Covers".

use std::io::Cursor;

use fast_image_resize::PixelType;
use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageFormat, ImageReader, RgbImage};

use super::render::{decode, dimensions, resize};
use super::{Error, background_permit, permit};

/// The side of a playlist cover, in pixels.
pub const SIDE: u32 = 1024;
/// The largest image uploaded, in bytes.
pub const UPLOAD_MAX: usize = 10 << 20;
/// Uploads need at least this many pixels on both sides.
pub const UPLOAD_MIN_SIDE: u32 = 600;
/// The quality of the JPEG saved.
const QUALITY: u8 = 90;

/// The collage of `covers`, the images of the albums of a playlist in order: 2×2 of the first four,
/// or the first alone when there are fewer than four. `None` without covers. The JPEG has no
/// metadata. A cover that cannot be decoded is an error: the caller gives only readable ones.
pub fn collage(covers: &[Vec<u8>]) -> Result<Option<Vec<u8>>, Error> {
    let tiles: &[Vec<u8>] = match covers.len() {
        0 => return Ok(None),
        1..=3 => &covers[..1],
        _ => &covers[..4],
    };
    let side = if tiles.len() == 1 { SIDE } else { SIDE / 2 };
    let mut canvas = RgbImage::new(SIDE, SIDE);
    for (i, bytes) in (0u32..).zip(tiles) {
        let tile = {
            let _permit = background_permit();
            square(decode(bytes)?, side)?
        };
        image::imageops::replace(
            &mut canvas,
            &tile,
            i64::from(i % 2 * side),
            i64::from(i / 2 * side),
        );
    }
    jpeg(&canvas).map(Some)
}

/// An image the owner uploads: JPEG, PNG or WebP, at most [`UPLOAD_MAX`] bytes. It is decoded,
/// turned as its EXIF orientation says, cut to its central square and saved again as a JPEG of
/// [`SIDE`] pixels: the metadata of the file, such as the place of a photo, does not get through.
pub fn upload(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.len() > UPLOAD_MAX {
        return Err(Error::Invalid(format!("more than {UPLOAD_MAX} bytes")));
    }
    let (width, height) = dimensions(bytes)?;
    if width.min(height) < UPLOAD_MIN_SIDE {
        return Err(Error::Invalid(format!(
            "each side needs at least {UPLOAD_MIN_SIDE} pixels"
        )));
    }
    normalize(bytes)
}

/// Normalize a JPEG, PNG or WebP to a square JPEG after the caller checks the upload size.
/// Author portraits have no minimum side length.
pub fn normalize(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let format = image::guess_format(bytes).map_err(|e| Error::Invalid(e.to_string()))?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return Err(Error::Invalid(format!(
            "{format:?}: only JPEG, PNG or WebP"
        )));
    }
    let tile = {
        let _permit = permit();
        square(decode(bytes)?, SIDE)?
    };
    // The central square turns with the image: turning the small tile spares a copy of the large one.
    let mut tile = DynamicImage::ImageRgb8(tile);
    tile.apply_orientation(orientation(bytes, format));
    jpeg(&tile.into_rgb8())
}

/// The sides of a generated image melodico takes, in pixels.
const GENERATED_SIDES: std::ops::RangeInclusive<u32> = 256..=4096;

/// An image an AI generated for a cover: checked as an upload (at most [`UPLOAD_MAX`]
/// bytes, a JPEG, PNG or WebP that decodes) and with each side from 256 to 4096 pixels, then saved
/// again as a JPEG of [`SIDE`] pixels, cut to its central square.
pub fn generated(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.len() > UPLOAD_MAX {
        return Err(Error::Invalid(format!("more than {UPLOAD_MAX} bytes")));
    }
    let (width, height) = dimensions(bytes)?;
    if !GENERATED_SIDES.contains(&width) || !GENERATED_SIDES.contains(&height) {
        return Err(Error::Invalid(format!(
            "{width}×{height}: each side goes from 256 to 4096 pixels"
        )));
    }
    normalize(bytes)
}

/// The EXIF orientation of the image in `bytes`; none when it has none or it cannot be read.
fn orientation(bytes: &[u8], format: ImageFormat) -> Orientation {
    ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .and_then(|mut decoder| decoder.orientation())
        .unwrap_or(Orientation::NoTransforms)
}

/// The central square of `image`, resized to `side` × `side`. The image becomes 8-bit RGB first,
/// in place when it is already, so that no copy keeps its depth.
fn square(image: DynamicImage, side: u32) -> Result<RgbImage, Error> {
    let image = image.into_rgb8();
    let short = image.width().min(image.height());
    let (x, y) = ((image.width() - short) / 2, (image.height() - short) / 2);
    let cut = if image.width() == image.height() {
        image.into_raw()
    } else {
        image::imageops::crop_imm(&image, x, y, short, short)
            .to_image()
            .into_raw()
    };
    let pixels = resize(cut, PixelType::U8x3, (short, short), (side, side))?;
    RgbImage::from_raw(side, side, pixels)
        .ok_or_else(|| Error::Internal("a resized image has the wrong size".to_owned()))
}

/// `image` as a JPEG, without metadata.
fn jpeg(image: &RgbImage) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode(
            image,
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|e| Error::Internal(format!("cannot encode an image: {e}")))?;
    Ok(out)
}

#[cfg(test)]
mod tests;
