//! Images from the generators: base64 decoded and checked to be a whole PNG or JPEG.

#[cfg(test)]
mod tests;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::AiError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn mime_type(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
        }
    }
}

/// A generated image: its file and what its header says.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
    /// The PNG or JPEG file.
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Image({:?}, {}×{}, {} bytes)",
            self.format,
            self.width,
            self.height,
            self.bytes.len()
        )
    }
}

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
/// The last chunk of every PNG: length 0, `IEND`, its CRC.
const PNG_END: &[u8] = b"\0\0\0\0IEND\xae\x42\x60\x82";

impl Image {
    /// The image encoded in base64 by a provider. Anything else than a PNG or a JPEG that starts
    /// and ends as one, with a size, is [`AiError::InvalidOutput`].
    pub(crate) fn from_base64(data: &str) -> Result<Self, AiError> {
        let bytes = STANDARD
            .decode(data.trim())
            .map_err(|_| AiError::InvalidOutput)?;
        Self::from_bytes(bytes)
    }

    // shortcut: checks the header, the size and the end of the file, not every pixel; decode it in
    // full (the image crate) when a broken image inside a whole file shows up.
    pub(crate) fn from_bytes(bytes: Vec<u8>) -> Result<Self, AiError> {
        let (format, (width, height)) =
            if bytes.starts_with(PNG_SIGNATURE) && bytes.ends_with(PNG_END) {
                (ImageFormat::Png, png_size(&bytes))
            } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) && bytes.ends_with(&[0xFF, 0xD9]) {
                (
                    ImageFormat::Jpeg,
                    jpeg_size(&bytes).ok_or(AiError::InvalidOutput)?,
                )
            } else {
                return Err(AiError::InvalidOutput);
            };
        if width == 0 || height == 0 {
            return Err(AiError::InvalidOutput);
        }
        Ok(Self {
            format,
            width,
            height,
            bytes,
        })
    }
}

fn be_u32(bytes: &[u8]) -> u32 {
    u32::from_be_bytes(bytes.try_into().expect("4 bytes"))
}

/// The size in the `IHDR` chunk, which follows the signature; (0, 0) without one.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    match bytes.get(12..24) {
        Some(ihdr) if &ihdr[..4] == b"IHDR" => (be_u32(&ihdr[4..8]), be_u32(&ihdr[8..12])),
        _ => (0, 0),
    }
}

/// The size in the first start-of-frame segment (SOF0 to SOF15 but DHT, JPG and DAC).
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        let segment = bytes.get(at..at + 9)?;
        if segment[0] != 0xFF {
            return None;
        }
        let marker = segment[1];
        if marker == 0xFF {
            at += 1; // fill byte
            continue;
        }
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            let height = u16::from_be_bytes([segment[5], segment[6]]);
            let width = u16::from_be_bytes([segment[7], segment[8]]);
            return Some((width.into(), height.into()));
        }
        at += 2 + usize::from(u16::from_be_bytes([segment[2], segment[3]]));
    }
}
