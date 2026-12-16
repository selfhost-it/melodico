//! A logo over the limits is refused before its pixels are allocated: a small file can hold a flat
//! image that decodes to 128 MiB. The peak RSS of the process is measured (Linux).

use std::io::Cursor;

use image::{ImageBuffer, ImageFormat, Rgba};

/// The most the peak RSS may grow while the logo is refused.
const LIMIT_KIB: u64 = 8 * 1024;

/// The peak RSS of the process since it was last reset, in KiB.
fn peak_kib() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

#[test]
fn a_logo_over_the_limits_takes_no_memory() {
    // 4096 × 4096 pixels, RGBA of 16 bits a channel.
    let mut png = Cursor::new(Vec::new());
    ImageBuffer::<Rgba<u16>, Vec<u16>>::new(4096, 4096)
        .write_to(&mut png, ImageFormat::Png)
        .unwrap();
    let png = png.into_inner();
    assert!(png.len() < melodico_media::logo::MAX_BYTES);

    // The peak starts again from the memory in use now.
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    let before = peak_kib();
    let logo = melodico_media::logo::reencode(&png);
    let grown = peak_kib() - before;
    eprintln!("a logo of 4096 × 4096 pixels: peak RSS grew by {grown} KiB");
    assert!(grown < LIMIT_KIB, "peak RSS grew by {grown} KiB");
    assert!(logo.is_err());
}
