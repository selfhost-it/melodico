//! The dominant color of a cover; its darker variant for the "ambient" background is in
//! `melodico_core::color`. See docs/images.md, "Dominant color".

use image::DynamicImage;
use image::imageops::FilterType;

/// The side of the thumbnail the color is computed on.
const THUMBNAIL: u32 = 64;
/// The clusters of k-means.
const CLUSTERS: usize = 5;
const ROUNDS: usize = 8;

/// The dominant color of `image`: the center of the largest of [`CLUSTERS`] k-means clusters of
/// the pixels of a 64×64 thumbnail. The same image gives the same color.
pub fn dominant(image: &DynamicImage) -> [u8; 3] {
    let thumbnail = image.resize_exact(THUMBNAIL, THUMBNAIL, FilterType::Triangle);
    let pixels: Vec<[f32; 3]> = thumbnail
        .to_rgb8()
        .pixels()
        .map(|p| p.0.map(f32::from))
        .collect();
    // The first centers: quantiles of the pixels by luminance, so no randomness.
    let mut sorted = pixels.clone();
    sorted.sort_by(|a, b| luma(a).total_cmp(&luma(b)));
    let mut centers: Vec<[f32; 3]> = (0..CLUSTERS)
        .map(|i| sorted[(2 * i + 1) * sorted.len() / (2 * CLUSTERS)])
        .collect();
    let mut sizes = vec![0usize; CLUSTERS];
    for _ in 0..ROUNDS {
        let mut sums = vec![[0f32; 3]; CLUSTERS];
        sizes = vec![0; CLUSTERS];
        for pixel in &pixels {
            let nearest = nearest(&centers, pixel);
            sizes[nearest] += 1;
            for (sum, channel) in sums[nearest].iter_mut().zip(pixel) {
                *sum += channel;
            }
        }
        for ((center, sum), &size) in centers.iter_mut().zip(&sums).zip(&sizes) {
            if size > 0 {
                #[allow(clippy::cast_precision_loss, reason = "at most 4096 pixels")]
                let size = size as f32;
                *center = sum.map(|s| s / size);
            }
        }
    }
    let largest = (0..CLUSTERS)
        .max_by_key(|&i| (sizes[i], CLUSTERS - i))
        .unwrap_or(0);
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a mean of channels, within 0..=255"
    )]
    centers[largest].map(|c| c.round().clamp(0.0, 255.0) as u8)
}

fn luma(pixel: &[f32; 3]) -> f32 {
    0.299 * pixel[0] + 0.587 * pixel[1] + 0.114 * pixel[2]
}

fn nearest(centers: &[[f32; 3]], pixel: &[f32; 3]) -> usize {
    let distance = |center: &[f32; 3]| -> f32 {
        center
            .iter()
            .zip(pixel)
            .map(|(c, p)| (c - p) * (c - p))
            .sum()
    };
    (0..centers.len())
        .min_by(|&a, &b| distance(&centers[a]).total_cmp(&distance(&centers[b])))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
