use std::io::Cursor;

use image::{ImageFormat, Rgb, RgbImage};

use super::{Error, SIDE, collage, generated, upload};

const RED: [u8; 3] = [220, 30, 30];
const GREEN: [u8; 3] = [30, 200, 60];
const BLUE: [u8; 3] = [30, 60, 220];
const YELLOW: [u8; 3] = [230, 210, 40];
const WHITE: [u8; 3] = [240, 240, 240];

/// An image of `width` × `height` in `format`, `left` on its left half and `right` on the other.
fn image(width: u32, height: u32, left: [u8; 3], right: [u8; 3], format: ImageFormat) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, _| {
        Rgb(if x < width / 2 { left } else { right })
    });
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, format).unwrap();
    out.into_inner()
}

fn plain(color: [u8; 3]) -> Vec<u8> {
    image(300, 200, color, color, ImageFormat::Png)
}

/// The JPEG `jpeg` with an EXIF block after its first marker: `orientation` (1 to 8) and a GPS
/// latitude.
fn with_exif(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    // TIFF, little endian: IFD0 with Orientation and the pointer to a GPS IFD with GPSLatitudeRef.
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    tiff.extend(2u16.to_le_bytes());
    tiff.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0]);
    tiff.extend(orientation.to_le_bytes());
    tiff.extend([0, 0]);
    tiff.extend([0x25, 0x88, 4, 0, 1, 0, 0, 0]);
    tiff.extend(38u32.to_le_bytes());
    tiff.extend(0u32.to_le_bytes());
    tiff.extend(1u16.to_le_bytes());
    tiff.extend([1, 0, 2, 0, 2, 0, 0, 0, b'N', 0, 0, 0]);
    tiff.extend(0u32.to_le_bytes());
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let length = u16::try_from(app1.len() + 2).unwrap();
    let mut out = jpeg[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(length.to_be_bytes());
    out.extend(app1);
    out.extend(&jpeg[2..]);
    out
}

/// The color of the JPEG `bytes` at `x`, `y`, and its size.
fn pixel(bytes: &[u8], x: u32, y: u32) -> ([u8; 3], (u32, u32)) {
    let image = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg)
        .unwrap()
        .into_rgb8();
    (image.get_pixel(x, y).0, image.dimensions())
}

/// Whether two colors are the same but for the losses of JPEG.
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 24)
}

fn assert_color(bytes: &[u8], x: u32, y: u32, want: [u8; 3]) {
    let (got, size) = pixel(bytes, x, y);
    assert_eq!(size, (SIDE, SIDE));
    assert!(near(got, want), "at {x},{y}: {got:?}, not {want:?}");
}

#[test]
fn without_albums_there_is_no_collage() {
    assert!(collage(Vec::<Vec<u8>>::new()).unwrap().is_none());
}

#[test]
fn one_album_fills_the_cover() {
    let cover = collage([plain(RED)]).unwrap().unwrap();
    for (x, y) in [(10, 10), (1000, 1000)] {
        assert_color(&cover, x, y, RED);
    }
}

#[test]
fn fewer_than_four_albums_give_the_cover_of_the_first() {
    let cover = collage([plain(RED), plain(GREEN), plain(BLUE)])
        .unwrap()
        .unwrap();
    for (x, y) in [(10, 10), (1000, 10), (10, 1000), (1000, 1000)] {
        assert_color(&cover, x, y, RED);
    }
}

#[test]
fn four_albums_or_more_make_a_2x2_of_the_first_four() {
    let four = [plain(RED), plain(GREEN), plain(BLUE), plain(YELLOW)];
    let mut five = four.to_vec();
    five.push(plain(WHITE));
    for covers in [&four[..], &five[..]] {
        let cover = collage(covers).unwrap().unwrap();
        assert_color(&cover, 256, 256, RED);
        assert_color(&cover, 768, 256, GREEN);
        assert_color(&cover, 256, 768, BLUE);
        assert_color(&cover, 768, 768, YELLOW);
    }
}

#[test]
fn a_collage_takes_the_central_square_of_each_cover() {
    // 300 × 100: the central square is the middle third, all green.
    let wide = RgbImage::from_fn(300, 100, |x, _| {
        Rgb(if (100..200).contains(&x) { GREEN } else { RED })
    });
    let mut png = Cursor::new(Vec::new());
    wide.write_to(&mut png, ImageFormat::Png).unwrap();
    let cover = collage([png.into_inner()]).unwrap().unwrap();
    for (x, y) in [(20, 512), (1000, 512)] {
        assert_color(&cover, x, y, GREEN);
    }
}

#[test]
fn a_file_that_is_not_an_image_is_refused() {
    for bytes in [
        &b"not an image at all"[..],
        b"",
        b"\x89PNG\r\n\x1a\n broken",
    ] {
        assert!(matches!(upload(bytes), Err(Error::Invalid(_))), "{bytes:?}");
    }
    // An image, but not one of the three formats.
    let gif = image(40, 40, RED, RED, ImageFormat::Gif);
    assert!(matches!(upload(&gif), Err(Error::Invalid(_))));
    let big = vec![0u8; super::UPLOAD_MAX + 1];
    assert!(matches!(upload(&big), Err(Error::Invalid(_))));
}

#[test]
fn the_minimum_side_applies_only_to_uploads() {
    let source = image(800, 599, RED, BLUE, ImageFormat::Png);
    assert!(matches!(upload(&source), Err(Error::Invalid(_))));
    assert!(generated(&source).is_ok());
}

#[test]
fn an_upload_is_cut_square_and_saved_without_its_metadata() {
    for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Jpeg] {
        let source = image(900, 600, RED, BLUE, format);
        let cover = upload(&source).unwrap();
        // The central square: the left half red, the right half blue.
        assert_color(&cover, 200, 512, RED);
        assert_color(&cover, 800, 512, BLUE);
    }
}

#[test]
fn an_upload_with_exif_and_gps_comes_out_turned_and_without_them() {
    let jpeg = image(900, 600, RED, BLUE, ImageFormat::Jpeg);
    // 6: turn 90° clockwise, so the left half goes on top.
    let source = with_exif(&jpeg, 6);
    assert!(source.windows(6).any(|w| w == b"Exif\0\0"));
    let cover = upload(&source).unwrap();
    assert!(!cover.windows(4).any(|w| w == b"Exif"), "EXIF left");
    assert!(
        !cover.windows(2).any(|w| w == [0xFF, 0xE1]),
        "an APP1 block left"
    );
    assert_color(&cover, 300, 100, RED);
    assert_color(&cover, 300, 900, BLUE);
}

#[test]
fn a_generated_image_becomes_a_square_jpeg_within_its_sides() {
    let png = image(1536, 1024, RED, BLUE, ImageFormat::Png);
    let jpeg = generated(&png).unwrap();
    let out = image::load_from_memory(&jpeg).unwrap();
    assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
    assert_eq!((out.width(), out.height()), (SIDE, SIDE));
    for (width, height) in [(255, 1024), (1024, 100), (4097, 1024)] {
        let small = image(width, height, RED, RED, ImageFormat::Png);
        assert!(
            matches!(generated(&small), Err(Error::Invalid(_))),
            "{width}×{height}"
        );
    }
    let broken = &png[..png.len() / 2];
    assert!(generated(broken).is_err());
    assert!(matches!(generated(b"not an image"), Err(Error::Invalid(_))));
}

#[test]
fn the_single_cover_fallback_reads_only_the_first_when_a_grid_is_impossible() {
    let expected = collage([plain(RED)]).unwrap().unwrap();
    for count in [2, 3] {
        let covers = (0..count).map(|index| {
            assert_eq!(index, 0);
            plain(RED)
        });
        assert_eq!(collage(covers).unwrap().unwrap(), expected);
    }
}

#[test]
fn only_errors_in_the_final_layout_count_in_album_order() {
    let bad = b"bad".to_vec();
    let first = b"\x89PNG\r\n\x1a\n".to_vec();
    // With an unknown length, the second tile may be attempted before discovering
    // the fallback. Its error matters only if there are four readable files.
    let few = [plain(RED), bad.clone(), plain(BLUE)];
    let mut available = few.iter();
    let fallback = collage(std::iter::from_fn(|| available.next()))
        .unwrap()
        .unwrap();
    assert_eq!(fallback, collage(&few[..1]).unwrap().unwrap());
    let last = [plain(RED), bad.clone(), plain(BLUE), plain(YELLOW)];
    let error = |covers: &[Vec<u8>]| collage(covers).unwrap_err().to_string();
    assert_eq!(error(&last), error(std::slice::from_ref(&bad)));
    let both = [first.clone(), bad, plain(BLUE), plain(YELLOW)];
    assert_ne!(error(&both), error(&last));
    assert_eq!(error(&both), error(&[first]));
}

#[test]
fn four_readable_files_are_enough_even_with_more_candidates() {
    let mut reads = 0;
    let covers = [RED, GREEN, BLUE, YELLOW, WHITE].into_iter().map(|color| {
        reads += 1;
        plain(color)
    });
    let _ = collage(covers).unwrap().unwrap();
    assert_eq!(reads, 4);
}

#[test]
fn a_skipped_source_can_rule_out_the_grid_before_the_next_tile() {
    use std::cell::Cell;

    struct Cover<'a>(&'a [u8], &'a Cell<usize>);

    impl AsRef<[u8]> for Cover<'_> {
        fn as_ref(&self) -> &[u8] {
            self.1.set(self.1.get() + 1);
            self.0
        }
    }

    let first = plain(RED);
    let expected = collage([&first]).unwrap();
    for missing in [1, 2] {
        let mut reads = 0;
        let decodes = Cell::new(0);
        let covers = (0..4).filter_map(|index| {
            reads += 1;
            (index != missing).then_some(Cover(&first, &decodes))
        });
        assert_eq!(collage(covers).unwrap(), expected);
        // After the missing file, the next successful read reveals the shortfall.
        // Skip decoding it and leave any remaining candidates unread.
        assert_eq!((reads, decodes.get()), (missing + 2, missing));
    }
}
