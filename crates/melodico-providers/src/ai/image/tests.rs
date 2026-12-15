use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{Image, ImageFormat, PNG_END, PNG_SIGNATURE};
use crate::ai::AiError;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = PNG_SIGNATURE.to_vec();
    bytes.extend([0, 0, 0, 13]);
    bytes.extend(b"IHDR");
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes.extend([8, 6, 0, 0, 0, 1, 2, 3, 4]); // depth, colour type, methods, CRC
    bytes.extend(PNG_END);
    bytes
}

fn jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![0xFF, 0xD8];
    bytes.extend([0xFF, 0xE0, 0, 16]); // APP0 (JFIF), 14 bytes of data
    bytes.extend(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    bytes.extend([0xFF, 0xFF]); // a fill byte before the next marker
    bytes.extend([0xC4, 0, 4, 0, 0]); // DHT, not a frame
    bytes.extend([0xFF, 0xC2, 0, 11, 8]); // SOF2: precision, height, width, components
    bytes.extend(height.to_be_bytes());
    bytes.extend(width.to_be_bytes());
    bytes.extend([1, 1, 0x11, 0]);
    bytes.extend([0xFF, 0xD9]);
    bytes
}

#[test]
fn a_png_and_a_jpeg_are_decoded_with_their_size() {
    let image = Image::from_base64(&STANDARD.encode(png(1024, 1024))).unwrap();
    assert_eq!(
        (image.format, image.width, image.height),
        (ImageFormat::Png, 1024, 1024)
    );
    assert_eq!(image.bytes, png(1024, 1024));
    let image = Image::from_base64(&STANDARD.encode(jpeg(1024, 768))).unwrap();
    assert_eq!(
        (image.format, image.width, image.height),
        (ImageFormat::Jpeg, 1024, 768)
    );
    assert_eq!(image.format.mime_type(), "image/jpeg");
}

#[test]
fn broken_or_other_files_are_invalid_output() {
    let mut truncated = png(1024, 1024);
    truncated.truncate(40);
    let mut no_frame = jpeg(1, 1);
    no_frame.drain(27..40); // the SOF2 segment
    let gif = b"GIF89a\x01\0\x01\0".to_vec();
    for bytes in [
        truncated,
        no_frame,
        png(0, 1024),
        jpeg(1024, 0),
        gif,
        Vec::new(),
    ] {
        assert_eq!(
            Image::from_bytes(bytes.clone()),
            Err(AiError::InvalidOutput),
            "{bytes:?}"
        );
    }
    assert_eq!(
        Image::from_base64("not base64!"),
        Err(AiError::InvalidOutput)
    );
}
