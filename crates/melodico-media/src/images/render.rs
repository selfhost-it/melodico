//! Decoding, resizing and encoding of images, a few at a time.

use std::io::Cursor;
use std::sync::{Condvar, Mutex, PoisonError};

use fast_image_resize::images::Image;
use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::codecs::jpeg::JpegEncoder;
use image::codecs::webp::WebPEncoder;
use image::{DynamicImage, ExtendedColorType, ImageReader, Limits};

use super::{Error, Format};

/// The most pixels of an image decoded: a larger one, such as a decompression bomb, is refused
/// before it is decoded.
pub const MAX_PIXELS: u64 = 50_000_000;
/// Images decoded at once, by the server and the scans together. A decode takes at most
/// [`MAX_DECODED`] bytes, and its conversion to 8-bit RGB as much again at most, so this bounds the
/// memory of the images whatever the number of requests.
const AT_ONCE: usize = 4;
/// Decodes the scans hold at once at most: a request always finds one that no scan holds.
pub const BACKGROUND_DECODES: usize = AT_ONCE - 1;
/// The most bytes of a decoded image: [`MAX_PIXELS`] in 8-bit RGBA. A source of 16 bits a channel
/// is refused above half of [`MAX_PIXELS`].
const MAX_DECODED: u64 = MAX_PIXELS * 4;
/// The quality of the JPEG images.
const JPEG_QUALITY: u8 = 85;

static BUSY: Mutex<usize> = Mutex::new(0);
static FREED: Condvar = Condvar::new();

/// One of the [`AT_ONCE`] decodes; dropping it lets another one start.
pub struct Permit(());

/// Waits until fewer than [`AT_ONCE`] images are being decoded. Hold the permit while the image
/// is in memory.
pub fn permit() -> Permit {
    acquire(AT_ONCE)
}

/// A [`permit`] for a scan: it waits while [`BACKGROUND_DECODES`] images are being decoded.
pub fn background_permit() -> Permit {
    acquire(BACKGROUND_DECODES)
}

fn acquire(limit: usize) -> Permit {
    let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    while *busy >= limit {
        busy = FREED.wait(busy).unwrap_or_else(PoisonError::into_inner);
    }
    *busy += 1;
    Permit(())
}

impl Drop for Permit {
    fn drop(&mut self) {
        *BUSY.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        // All: one woken scan could not take the decode a request waits for.
        FREED.notify_all();
    }
}

/// The width and the height of the image in `bytes`, read from its header: nothing is decoded.
pub fn dimensions(bytes: &[u8]) -> Result<(u32, u32), Error> {
    reader(bytes)?
        .into_dimensions()
        .map_err(|e| Error::Invalid(e.to_string()))
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, Error> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::Invalid(e.to_string()))
}

/// The image in `bytes` (JPEG, PNG, WebP, GIF, BMP or ICO), at most [`MAX_PIXELS`]: its size is
/// read from its header first. Call it holding a [`permit`].
pub fn decode(bytes: &[u8]) -> Result<DynamicImage, Error> {
    let invalid = |e: image::ImageError| Error::Invalid(e.to_string());
    let (width, height) = dimensions(bytes)?;
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Error::TooLarge { width, height });
    }
    let mut reader = reader(bytes)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(width);
    limits.max_image_height = Some(height);
    limits.max_alloc = Some(MAX_DECODED);
    reader.limits(limits);
    reader.decode().map_err(invalid)
}

/// The image in `bytes` with its longest side at most `size`, in `format`.
pub(super) fn render(bytes: &[u8], size: u32, format: Format) -> Result<Vec<u8>, Error> {
    let _permit = permit();
    let image = decode(bytes)?;
    let (width, height) = (image.width(), image.height());
    let (to_width, to_height) = fit(width, height, size);
    let (pixels, pixel_type, color) = match format {
        Format::WebP if image.color().has_alpha() => (
            image.into_rgba8().into_raw(),
            PixelType::U8x4,
            ExtendedColorType::Rgba8,
        ),
        // An opaque source, as every JPEG, is decoded in RGB already: no copy of its pixels.
        Format::WebP | Format::Jpeg => (
            image.into_rgb8().into_raw(),
            PixelType::U8x3,
            ExtendedColorType::Rgb8,
        ),
    };
    let pixels = resize(pixels, pixel_type, (width, height), (to_width, to_height))?;
    let mut out = Vec::new();
    let encoded = match format {
        // shortcut: the WebP encoder of the image crate is lossless only, so photos weigh more than
        // a lossy WebP; move to a lossy encoder if the size of the covers matters.
        Format::WebP => {
            WebPEncoder::new_lossless(&mut out).encode(&pixels, to_width, to_height, color)
        }
        Format::Jpeg => JpegEncoder::new_with_quality(&mut out, JPEG_QUALITY)
            .encode(&pixels, to_width, to_height, color),
    };
    encoded.map_err(|e| Error::Internal(format!("cannot encode an image: {e}")))?;
    Ok(out)
}

/// The size of an image of `width` × `height` with its longest side at most `size`, its
/// proportions kept; never larger than it is.
pub(super) fn fit(width: u32, height: u32, size: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= size {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(size) + u64::from(longest) / 2) / u64::from(longest);
        u32::try_from(scaled).unwrap_or(size).max(1)
    };
    (scale(width), scale(height))
}

/// `pixels` of `from` resized to `to` with Lanczos3.
pub(super) fn resize(
    pixels: Vec<u8>,
    pixel_type: PixelType,
    from: (u32, u32),
    to: (u32, u32),
) -> Result<Vec<u8>, Error> {
    if from == to {
        return Ok(pixels);
    }
    let failed =
        |e: &dyn std::fmt::Display| Error::Internal(format!("cannot resize an image: {e}"));
    let source = Image::from_vec_u8(from.0, from.1, pixels, pixel_type).map_err(|e| failed(&e))?;
    let mut resized = Image::new(to.0, to.1, pixel_type);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    Resizer::new()
        .resize(&source, &mut resized, &options)
        .map_err(|e| failed(&e))?;
    Ok(resized.into_vec())
}
