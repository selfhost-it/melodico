use image::{DynamicImage, Rgb, RgbImage};

use super::dominant;

fn solid(color: [u8; 3]) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_pixel(300, 300, Rgb(color)))
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 2)
}

#[test]
fn a_solid_image_gives_its_color() {
    for color in [[200, 30, 30], [20, 120, 220], [250, 250, 250], [0, 0, 0]] {
        let got = dominant(&solid(color));
        assert!(near(got, color), "{color:?} gave {got:?}");
    }
}

#[test]
fn the_color_of_most_of_the_image_wins() {
    // Two thirds blue on the left, a third orange on the right.
    let image = RgbImage::from_fn(300, 300, |x, _| {
        if x < 200 {
            Rgb([30, 60, 200])
        } else {
            Rgb([240, 140, 20])
        }
    });
    let got = dominant(&DynamicImage::ImageRgb8(image));
    assert!(near(got, [30, 60, 200]), "{got:?}");
}
