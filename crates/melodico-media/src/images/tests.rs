use std::fs::{self, File};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, mpsc};
use std::time::{Duration, SystemTime};

use image::{ColorType, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};

use super::cache::Cache;
use super::render::{fit, render};
use super::{Error, Format, Images, background_permit, permit};

/// A PNG of `width` × `height`.
fn png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_pixel(width, height, Rgb([200, 40, 40]));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

fn dimensions(bytes: &[u8]) -> (u32, u32) {
    let image = image::load_from_memory(bytes).unwrap();
    (image.width(), image.height())
}

/// The header of a 24-bit BMP of `side` × `side` pixels, without its pixels.
fn bmp_header(side: i32) -> Vec<u8> {
    let mut bmp = b"BM".to_vec();
    for field in [0u32, 0, 54, 40] {
        bmp.extend(field.to_le_bytes());
    }
    bmp.extend(side.to_le_bytes());
    bmp.extend(side.to_le_bytes());
    bmp.extend(1u16.to_le_bytes());
    bmp.extend(24u16.to_le_bytes());
    bmp.extend([0u8; 24]);
    bmp
}

/// The CRC of a PNG chunk.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The start of an RGBA PNG of `side` × `side` pixels with `depth` bits a channel, without its
/// pixels.
fn png_header(side: u32, depth: u8) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        png.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
        let body = [kind, data].concat();
        png.extend(&body);
        png.extend(crc32(&body).to_be_bytes());
    };
    let mut header = [side.to_be_bytes(), side.to_be_bytes()].concat();
    header.extend([depth, 6, 0, 0, 0]);
    chunk(b"IHDR", &header);
    chunk(b"IDAT", &[0x78, 0x9c, 0, 0]);
    chunk(b"IEND", &[]);
    png
}

#[test]
fn an_image_fits_its_size_and_keeps_its_proportions() {
    assert_eq!(fit(1000, 500, 256), (256, 128));
    assert_eq!(fit(500, 1000, 64), (32, 64));
    assert_eq!(fit(3000, 1, 64), (64, 1));
    // Never larger than it is.
    assert_eq!(fit(100, 80, 512), (100, 80));
}

#[test]
fn an_image_is_resized_and_encoded() {
    let webp = render(&png(600, 300), 128, Format::WebP).unwrap();
    assert_eq!(image::guess_format(&webp).unwrap(), ImageFormat::WebP);
    assert_eq!(dimensions(&webp), (128, 64));
    let jpeg = render(&png(300, 600), 256, Format::Jpeg).unwrap();
    assert_eq!(image::guess_format(&jpeg).unwrap(), ImageFormat::Jpeg);
    assert_eq!(dimensions(&jpeg), (128, 256));
}

#[test]
fn a_webp_is_rgb_unless_its_source_has_transparency() {
    let webp = render(&png(1024, 1024), 512, Format::WebP).unwrap();
    let image = image::load_from_memory(&webp).unwrap();
    assert_eq!(image.color(), ColorType::Rgb8);
    assert_eq!((image.width(), image.height()), (512, 512));
    let near = |pixel: &Rgb<u8>| (0..3).all(|c| pixel[c].abs_diff([200, 40, 40][c]) <= 1);
    assert!(image.to_rgb8().pixels().all(near));

    let mut source = RgbaImage::from_pixel(64, 64, Rgba([200, 40, 40, 255]));
    source.put_pixel(3, 5, Rgba([0, 0, 0, 0]));
    let mut out = Cursor::new(Vec::new());
    source.write_to(&mut out, ImageFormat::Png).unwrap();
    let webp = render(out.get_ref(), 64, Format::WebP).unwrap();
    let image = image::load_from_memory(&webp).unwrap();
    assert_eq!(image.color(), ColorType::Rgba8);
    assert_eq!(image.to_rgba8(), source);
}

#[test]
fn the_dimensions_come_from_the_header() {
    // A header without its pixels: nothing is decoded.
    assert_eq!(
        super::dimensions(&bmp_header(10_000)).unwrap(),
        (10_000, 10_000)
    );
    assert_eq!(super::dimensions(&png(600, 300)).unwrap(), (600, 300));
    assert!(super::dimensions(b"not an image").is_err());
}

#[test]
fn a_deep_image_is_refused_before_it_is_decoded() {
    // 6000 × 6000 in RGBA takes 288 MB with 16 bits a channel, over the most of a decode; with 8
    // bits it takes 144 MB and is let through, to fail only on its missing pixels.
    let refused = |depth| match super::render::decode(&png_header(6000, depth)) {
        Err(Error::Invalid(e)) => e.to_lowercase().contains("limit"),
        other => panic!("{other:?}"),
    };
    assert!(refused(16));
    assert!(!refused(8));
}

#[test]
fn an_image_too_large_is_refused_before_it_is_decoded() {
    match render(&bmp_header(10_000), 64, Format::WebP) {
        Err(Error::TooLarge { width, height }) => assert_eq!((width, height), (10_000, 10_000)),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        render(b"not an image", 64, Format::WebP),
        Err(Error::Invalid(_))
    ));
}

#[tokio::test]
async fn an_image_is_made_once_then_read_from_the_cache() {
    let data = tempfile::tempdir().unwrap();
    let images = Images::new(data.path(), 1 << 20);
    let hash = "ab12";
    let made = images
        .get(hash, 64, Format::WebP, || Ok(png(200, 200)))
        .await
        .unwrap();
    assert_eq!(dimensions(&made), (64, 64));
    let file = data.path().join("cache/images/ab12-64.webp");
    assert_eq!(fs::read(&file).unwrap(), made);
    assert_eq!(images.cache_size(), made.len() as u64);
    let cached = images
        .get(hash, 64, Format::WebP, || {
            panic!("the source is read again")
        })
        .await
        .unwrap();
    assert_eq!(cached, made);
}

#[tokio::test]
async fn at_most_4_sources_are_read_at_once() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let (running, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let requests: Vec<_> = (0..50)
        .map(|n| {
            let (images, running, most) = (images.clone(), running.clone(), most.clone());
            tokio::spawn(async move {
                let load = move || {
                    most.fetch_max(running.fetch_add(1, SeqCst) + 1, SeqCst);
                    std::thread::sleep(Duration::from_millis(20));
                    running.fetch_sub(1, SeqCst);
                    Ok(png(10, 10))
                };
                images
                    .get(&format!("{n:02x}"), 64, Format::WebP, load)
                    .await
            })
        })
        .collect();
    for request in requests {
        request.await.unwrap().unwrap();
    }
    let most = most.load(SeqCst);
    assert!((1..=4).contains(&most), "{most} at once");
}

#[tokio::test]
async fn a_cached_image_does_not_wait_for_the_sources_being_read() {
    let data = tempfile::tempdir().unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let get = |hash: &'static str, wait: Option<mpsc::Receiver<()>>| {
        let images = images.clone();
        let (started, start) = tokio::sync::oneshot::channel();
        let load = move || {
            started.send(()).ok();
            // Until the sender is dropped, also by a failed assertion.
            wait.and_then(|wait| wait.recv().ok());
            Ok(png(10, 10))
        };
        let made = tokio::spawn(async move { images.get(hash, 64, Format::WebP, load).await });
        (made, start)
    };
    get("ab", None).0.await.unwrap().unwrap();
    let (mut slow, mut gates) = (Vec::new(), Vec::new());
    for hash in ["00", "01", "02", "03"] {
        let (gate, wait) = mpsc::channel();
        let (made, start) = get(hash, Some(wait));
        start.await.unwrap();
        slow.push(made);
        gates.push(gate);
    }
    let cached = tokio::time::timeout(Duration::from_secs(1), get("ab", None).0).await;
    cached.expect("the cache answers").unwrap().unwrap();
    drop(gates);
    for made in slow {
        made.await.unwrap().unwrap();
    }
}

#[tokio::test]
async fn a_request_outside_the_cache_is_refused() {
    let data = tempfile::tempdir().unwrap();
    let images = Images::new(data.path(), 1 << 20);
    for (hash, size) in [("../x", 64), ("AB", 64), ("", 64), ("ab", 100)] {
        let got = images
            .get(hash, size, Format::WebP, || Ok(png(10, 10)))
            .await;
        assert!(matches!(got, Err(Error::Invalid(_))), "{hash} {size}");
    }
}

#[test]
fn past_its_ceiling_the_cache_drops_the_images_used_least_recently() {
    let dir = tempfile::tempdir().unwrap();
    // Not an image of the cache: the logos of the radio, and a file being written.
    fs::create_dir(dir.path().join("radio")).unwrap();
    fs::write(dir.path().join("radio/logo.png"), [0; 200]).unwrap();
    fs::write(dir.path().join(".b.1.1"), [0; 50]).unwrap();
    let cache = Cache::new(dir.path().to_path_buf(), 100);
    assert_eq!(cache.size(), 0);
    let age = |name: &str, seconds: u64| {
        let time = SystemTime::now() - Duration::from_secs(seconds);
        File::options()
            .append(true)
            .open(dir.path().join(name))
            .unwrap()
            .set_modified(time)
            .unwrap();
    };
    cache.store("a", &[1; 40]);
    cache.store("b", &[2; 40]);
    age("b", 30);
    // Each read makes `a` the most recent, even across a restart.
    let modified = || {
        fs::metadata(dir.path().join("a"))
            .unwrap()
            .modified()
            .unwrap()
    };
    for seconds in [100, 60] {
        age("a", seconds);
        let before = modified();
        assert_eq!(cache.read("a").unwrap(), [1; 40]);
        assert!(modified() > before);
    }
    drop(cache);
    let cache = Cache::new(dir.path().to_path_buf(), 100);
    assert_eq!(cache.size(), 80);
    cache.store("c", &[3; 40]);
    assert_eq!(cache.size(), 80);
    assert!(!dir.path().join("b").exists());
    assert!(dir.path().join("a").exists() && dir.path().join("c").exists());
    assert_eq!(cache.read("b"), None);
    assert_eq!(
        fs::read(dir.path().join("radio/logo.png")).unwrap(),
        [0; 200]
    );
    assert_eq!(fs::read(dir.path().join(".b.1.1")).unwrap(), [0; 50]);
    // The images already there count.
    assert_eq!(Cache::new(dir.path().to_path_buf(), 100).size(), 80);
}

#[test]
fn a_scan_leaves_one_decode_to_the_requests() {
    let scan: Vec<_> = (0..3).map(|_| background_permit()).collect();
    let (sent, fourth) = mpsc::channel();
    std::thread::spawn(move || {
        let _permit = background_permit();
        sent.send(()).unwrap();
    });
    assert!(fourth.recv_timeout(Duration::from_millis(200)).is_err());
    // A request gets its decode while the scan holds three.
    drop(permit());
    drop(scan);
    fourth.recv_timeout(Duration::from_secs(10)).unwrap();
}
