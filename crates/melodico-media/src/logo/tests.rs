use std::io::Cursor;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::http::header;
use axum::routing::get;
use image::{ImageBuffer, ImageFormat, ImageReader, Rgb, RgbImage, Rgba};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use super::{AT_ONCE, Logo, Logos, MAX_BYTES, placeholder, reencode};
use crate::outbound::Outbound;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    RgbImage::from_pixel(width, height, Rgb([200, 30, 30]))
        .write_to(&mut bytes, ImageFormat::Png)
        .unwrap();
    bytes.into_inner()
}

fn size(png: &[u8]) -> (u32, u32) {
    let reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    reader.into_dimensions().unwrap()
}

/// A fake station site: `/logo.png` (300×200), `/small.jpg` (a JPEG of 40×40), `/huge.png`
/// (more than 1 MiB), `/page` (HTML), `/garbage.png` (no image), `/slow.png` (answers after a
/// minute), `/late.png` (answers after 300 ms), and counts the requests.
async fn site() -> (SocketAddr, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let mut jpeg = Cursor::new(Vec::new());
    RgbImage::from_pixel(40, 40, Rgb([0, 0, 255]))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    let jpeg = jpeg.into_inner();
    let app = Router::new()
        .route(
            "/logo.png",
            get(|| async { ([(header::CONTENT_TYPE, "image/png")], png(300, 200)) }),
        )
        .route(
            "/small.jpg",
            get(move || async move { ([(header::CONTENT_TYPE, "image/jpeg")], jpeg) }),
        )
        .route(
            "/huge.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    vec![0_u8; MAX_BYTES + 1],
                )
            }),
        )
        .route(
            "/slow.png",
            get(|| async {
                tokio::time::sleep(Duration::from_mins(1)).await;
                ([(header::CONTENT_TYPE, "image/png")], png(16, 16))
            }),
        )
        .route(
            "/late.png",
            get(|| async {
                tokio::time::sleep(Duration::from_millis(300)).await;
                ([(header::CONTENT_TYPE, "image/png")], png(16, 16))
            }),
        )
        .route(
            "/page",
            get(|| async { ([(header::CONTENT_TYPE, "text/html")], "<html></html>") }),
        )
        .route(
            "/garbage.png",
            get(|| async { ([(header::CONTENT_TYPE, "image/png")], "not an image") }),
        )
        .layer(axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                counter.fetch_add(1, Ordering::SeqCst);
                next.run(request)
            },
        ));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, hits)
}

/// Logos that reach the fake site as `logos.test`, cached in `dir`.
fn logos(address: SocketAddr, dir: &Path) -> Logos {
    Logos {
        outbound: Outbound::resolving("logos.test", address),
        dir: dir.to_owned(),
        downloads: std::sync::Mutex::default(),
        decodes: Arc::new(Semaphore::new(AT_ONCE)),
    }
}

#[test]
fn a_logo_is_reencoded_as_a_small_png() {
    let (width, height) = size(&reencode(&png(300, 200)).unwrap());
    assert!(
        width == 128 && (85..=86).contains(&height),
        "{width}×{height}"
    );
    assert_eq!(size(&reencode(&png(16, 16)).unwrap()), (16, 16));
    assert!(reencode(b"<svg></svg>").is_err());
    assert!(reencode(&png(5000, 10)).is_err());
}

#[test]
fn a_logo_of_2048_pixels_a_side_is_the_largest_decoded() {
    assert!(reencode(&png(2049, 1)).is_err());
    // 16 bits a channel: the most memory a logo of this size takes.
    let mut largest = Cursor::new(Vec::new());
    ImageBuffer::<Rgba<u16>, Vec<u16>>::new(2048, 2048)
        .write_to(&mut largest, ImageFormat::Png)
        .unwrap();
    assert_eq!(size(&reencode(largest.get_ref()).unwrap()), (128, 128));
}

#[test]
fn a_placeholder_shows_the_initials_on_a_palette_color() {
    let svg = placeholder("radio  deejay milano");
    assert!(svg.contains(">RD</text>"), "{svg}");
    assert!(svg.contains("fill=\"#"), "{svg}");
    assert_eq!(placeholder("radio deejay"), placeholder("radio deejay"));
    assert!(placeholder("<script>").contains(">S</text>"));
    assert!(placeholder("").contains(">?</text>"));
}

#[tokio::test]
async fn a_logo_is_downloaded_once_and_then_read_from_the_cache() {
    let (address, hits) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = logos(address, dir.path());
    let url = format!("http://logos.test:{}/logo.png", address.port());
    let Logo::Png(first) = logos.get(&url, "Radio").await else {
        panic!("no logo")
    };
    assert_eq!(size(&first).0, 128);
    assert_eq!(logos.get(&url, "Radio").await, Logo::Png(first));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    let jpeg = format!("http://logos.test:{}/small.jpg", address.port());
    let Logo::Png(small) = logos.get(&jpeg, "Radio").await else {
        panic!("no logo")
    };
    assert_eq!(size(&small), (40, 40));
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_for_the_same_logo_at_once_download_it_once() {
    let (address, hits) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = Arc::new(logos(address, dir.path()));
    let url = format!("http://logos.test:{}/logo.png", address.port());
    let requests: Vec<_> = (0..20)
        .map(|_| {
            let (logos, url) = (logos.clone(), url.clone());
            tokio::spawn(async move { logos.get(&url, "Radio").await })
        })
        .collect();
    for request in requests {
        assert!(matches!(request.await.unwrap(), Logo::Png(_)));
    }
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_logo_whose_request_is_dropped_is_still_cached() {
    let (address, hits) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = logos(address, dir.path());
    let url = format!("http://logos.test:{}/late.png", address.port());
    let dropped = tokio::time::timeout(Duration::from_millis(100), logos.get(&url, "Radio")).await;
    assert!(dropped.is_err(), "{dropped:?}");
    // Waits for the download of the dropped request, then finds its logo in the cache.
    assert!(matches!(logos.get(&url, "Radio").await, Logo::Png(_)));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn slow_hosts_do_not_delay_the_logos_of_other_hosts() {
    let (address, _) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = Arc::new(logos(address, dir.path()));
    let port = address.port();
    let slow: Vec<_> = (0..4 * AT_ONCE)
        .map(|n| {
            let logos = logos.clone();
            let url = format!("http://logos.test:{port}/slow.png?{n}");
            tokio::spawn(async move { logos.get(&url, "Slow").await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let url = format!("http://logos.test:{port}/logo.png");
    let logo = tokio::time::timeout(Duration::from_secs(5), logos.get(&url, "Radio")).await;
    assert!(matches!(logo, Ok(Logo::Png(_))), "{logo:?}");
    assert!(slow.iter().all(|request| !request.is_finished()));
    slow.iter().for_each(tokio::task::JoinHandle::abort);
}

#[tokio::test]
async fn a_logo_that_cannot_be_had_is_a_placeholder_tried_again_a_day_later() {
    let (address, hits) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = logos(address, dir.path());
    let port = address.port();
    for path in ["huge.png", "page", "garbage.png", "missing.png"] {
        let url = format!("http://logos.test:{port}/{path}");
        assert_eq!(
            logos.get(&url, "Radio Uno").await,
            Logo::Placeholder(placeholder("Radio Uno")),
            "{path}"
        );
        logos.get(&url, "Radio Uno").await;
    }
    assert_eq!(hits.load(Ordering::SeqCst), 4);
    for marker in std::fs::read_dir(dir.path()).unwrap() {
        let marker = std::fs::File::open(marker.unwrap().path()).unwrap();
        marker
            .set_modified(std::time::SystemTime::UNIX_EPOCH)
            .unwrap();
    }
    logos
        .get(&format!("http://logos.test:{port}/page"), "Radio Uno")
        .await;
    assert_eq!(hits.load(Ordering::SeqCst), 5);
    let db = melodico_core::db::Db::open(dir.path()).await.unwrap();
    let text = melodico_core::metrics::metrics().render(&db);
    assert!(text.contains(r#"cache_lookups_total{cache="station_logo",result="negative"}"#));
    assert!(text.contains(r#"cache_lookups_total{cache="station_logo",result="invalid"}"#));
    db.close().await;
    for url in ["", "  ", "not a url", "ftp://logos.test/logo.png"] {
        assert_eq!(
            logos.get(url, "Radio Uno").await,
            Logo::Placeholder(placeholder("Radio Uno")),
            "{url}"
        );
    }
}

#[tokio::test]
async fn a_logo_on_a_private_address_is_never_requested() {
    let (address, hits) = site().await;
    let dir = tempfile::tempdir().unwrap();
    let logos = logos(address, dir.path());
    for url in [
        format!("http://127.0.0.1:{}/logo.png", address.port()),
        format!("http://localhost:{}/logo.png", address.port()),
        "http://169.254.169.254/latest/meta-data/".to_owned(),
    ] {
        assert!(
            matches!(logos.get(&url, "X").await, Logo::Placeholder(_)),
            "{url}"
        );
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}
