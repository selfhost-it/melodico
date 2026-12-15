use super::*;

#[test]
fn a_jpeg_has_its_start_and_end_markers() {
    assert!(is_jpeg(&[0xFF, 0xD8, 0xFF, 0xE0, 0, 0xFF, 0xD9]));
    assert!(!is_jpeg(&[0xFF, 0xD8, 0xFF, 0xE0, 0]), "cut short");
    assert!(!is_jpeg(b"\x89PNG\r\n\x1a\n"));
    assert!(!is_jpeg(&[]));
}

#[tokio::test]
async fn writes_the_file_and_leaves_no_temporary_file() {
    let dir = std::env::temp_dir().join(format!("melodico-archive-{}", std::process::id()));
    let file = dir.join("albums").join("1.json");
    write_atomic(&file, b"{}").await.unwrap();
    write_atomic(&file, b"{\"id\": 1}").await.unwrap();
    assert_eq!(tokio::fs::read(&file).await.unwrap(), b"{\"id\": 1}");
    let names: Vec<_> = std::fs::read_dir(dir.join("albums"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["1.json"]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_missing_or_damaged_file_reads_as_none() {
    let dir = std::env::temp_dir().join(format!("melodico-archive-read-{}", std::process::id()));
    let file = dir.join("1.json");
    let id = |raw: &Value| serde_json::from_value::<u64>(raw["id"].clone());
    assert_eq!(read_json(&file, id).await, None);
    write_atomic(&file, b"{\"id\": ").await.unwrap();
    assert_eq!(read_json(&file, id).await, None);
    write_atomic(&file, b"{\"id\": 7}").await.unwrap();
    assert_eq!(read_json(&file, id).await, Some(7));
    std::fs::remove_dir_all(dir).unwrap();
}
