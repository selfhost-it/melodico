//! A separate process for the process-wide cache gauge.
use std::fs;
use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use image::{ImageFormat, RgbImage};
use melodico_core::{
    db::Db,
    metrics::{caches::Cache, metrics},
};
use melodico_media::images::{Format, Images};
use tokio::sync::Barrier;

#[tokio::test]
async fn concurrent_cold_and_warm_requests_pay_for_one_image() {
    let data = tempfile::tempdir().unwrap();
    let db = Db::open(data.path()).await.unwrap();
    let images = Arc::new(Images::new(data.path(), 1 << 20));
    let loads = Arc::new(AtomicUsize::new(0));
    for _ in 0..2 {
        let start = Arc::new(Barrier::new(4));
        let mut requests = Vec::new();
        for _ in 0..4 {
            let (images, loads, start) = (images.clone(), loads.clone(), start.clone());
            requests.push(tokio::spawn(async move {
                start.wait().await;
                images
                    .get("ab", 64, Format::WebP, move || {
                        loads.fetch_add(1, Ordering::SeqCst);
                        let mut out = Cursor::new(Vec::new());
                        RgbImage::new(256, 256)
                            .write_to(&mut out, ImageFormat::Png)
                            .unwrap();
                        Ok(out.into_inner())
                    })
                    .await
                    .unwrap()
            }));
        }
        let mut responses = Vec::new();
        for request in requests {
            responses.push(request.await.unwrap());
        }
        let dir = data.path().join("cache/images");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        let file = fs::read(dir.join("ab-64.webp")).unwrap();
        assert!(responses.iter().all(|bytes| bytes == &file));
        let bytes = file.len() as u64;
        let gauge = format!(r#"melodico_cache_bytes{{cache="images"}} {bytes}"#);
        let metrics = metrics().render(&db);
        assert_eq!(images.cache_size(), bytes);
        assert!(metrics.lines().any(|line| line == gauge));
        assert_eq!(loads.load(Ordering::SeqCst), 1);
    }
    let text = metrics().render(&db);
    assert!(text.contains(r#"cache_builds_total{cache="cover",result="ok"} 1"#));
    assert!(text.contains(r#"cache_builds_active{cache="cover"} 0"#));
    assert!(text.contains(r#"cache_lookups_total{cache="cover",result="hit"} 7"#));
    assert!(text.contains(r#"cache_lookups_total{cache="cover",result="miss"} 1"#));

    let dir = data.path().join("cache/images");
    fs::write(dir.join("ab-64.webp"), b"broken").unwrap();
    images
        .get_for(Cache::Portrait, "ab", 64, Format::WebP, || unreachable!())
        .await
        .unwrap();
    fs::create_dir(dir.join("ac-64.jpg")).unwrap();
    let result = images
        .get_for(Cache::BookCover, "ac", 64, Format::Jpeg, || {
            Err(std::io::Error::other("private-name"))
        })
        .await;
    assert!(result.is_err());
    let small = Images::new(data.path(), 0);
    small
        .get("ad", 64, Format::WebP, || {
            let mut bytes = Cursor::new(Vec::new());
            RgbImage::new(1, 1)
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            Ok(bytes.into_inner())
        })
        .await
        .unwrap();
    let text = metrics().render(&db);
    assert!(text.contains(r#"cache_lookups_total{cache="portrait",result="invalid"} 1"#));
    assert!(text.contains(r#"cache_lookups_total{cache="book_cover",result="error"} 1"#));
    assert!(text.contains(r#"cache_evictions_total{cache="images",reason="size"} 2"#));
    assert!(!text.contains("private-name"));
    db.close().await;
}
