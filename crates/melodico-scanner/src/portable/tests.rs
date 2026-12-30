use std::{fs, os::unix::fs::symlink, path::Path};

use super::{Document, associate, directory, read};
use melodico_core::collection::{Error, FILE_NAME};
use serde_json::{Value, json};

fn release(path: &str, fingerprint: &str) -> Value {
    json!({
        "album":{"title":{"value":"Album"},"musicBrainzRelease":{"value":"a"},
                 "musicBrainzReleaseGroup":{"value":"x"}},
        "tracks":[{"path":path,"fingerprint":fingerprint,"durationMs":12000,
                   "title":{"value":"Title"},"artists":{"value":["Artist"]},
                   "disc":{"value":1},"number":{"value":2}}]
    })
}

#[test]
fn validate_whole_document_and_never_follow_links() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE_NAME);
    let fd = directory(dir.path(), Path::new("")).unwrap();
    assert!(matches!(read(&fd), Document::Missing));
    let mut value = json!({"format":"melodico","type":"album","schemaVersion":1,
                           "album":{"title":{"value":"New","source":"manual"}}});
    fs::write(&path, value.to_string()).unwrap();
    assert!(matches!(read(&fd), Document::Valid { .. }));
    value["tracks"] = json!([{"path":"song.mp3"}]);
    fs::write(&path, value.to_string()).unwrap();
    assert!(matches!(
        read(&fd),
        Document::Invalid(Error::InvalidField { .. })
    ));
    value["schemaVersion"] = json!(999);
    fs::write(&path, value.to_string()).unwrap();
    assert!(matches!(
        read(&fd),
        Document::Invalid(Error::UnsupportedVersion(999))
    ));
    fs::rename(&path, dir.path().join("other")).unwrap();
    symlink("other", &path).unwrap();
    assert!(matches!(read(&fd), Document::Unreadable));
    symlink(dir.path(), dir.path().join("link")).unwrap();
    assert!(directory(dir.path(), Path::new("link")).is_err());
    assert!(directory(dir.path(), Path::new("../")).is_err());
}

#[test]
fn relative_paths_then_unique_fingerprints_across_discs() {
    let mut file = release("CD1/a.mp3", "one");
    let mut tags = release("Disc 2/b.mp3", "one");
    assert_eq!(associate(&file, &tags, &[]).tracks, [Some(0)]);
    let copy = tags["tracks"][0].clone();
    tags["tracks"].as_array_mut().unwrap().push(copy);
    tags["tracks"][1]["path"] = json!("Disc 2/c.mp3");
    let result = associate(&file, &tags, &[]);
    assert_eq!(result.tracks, [None, None]);
    assert!(result.ambiguous);
    file["tracks"][0]["path"] = json!("Disc 2/c.mp3");
    assert_eq!(associate(&file, &tags, &[]).tracks, [None, Some(0)]);
}

#[test]
fn replacement_is_unique_in_both_directions_and_edition_is_checked_first() {
    let file = release("old.mp3", "one");
    let mut tags = release("new.flac", "two");
    assert_eq!(associate(&file, &tags, &[]).tracks, [Some(0)]);
    tags["album"]["musicBrainzRelease"]["value"] = json!("b");
    let result = associate(&file, &tags, &[Some(0)]);
    assert!(result.edition);
    assert_eq!(result.tracks, [None]);
    tags["album"]["musicBrainzRelease"] = Value::Null;
    assert_eq!(associate(&file, &tags, &[]).tracks, [Some(0)]);
    tags["tracks"][0]["number"]["value"] = json!(3);
    assert_eq!(associate(&file, &tags, &[]).tracks, [None]);
    tags["tracks"][0]["number"]["value"] = json!(2);
    let copy = release("other.flac", "three");
    tags["tracks"]
        .as_array_mut()
        .unwrap()
        .push(copy["tracks"][0].clone());
    assert_eq!(associate(&file, &tags, &[]).tracks, [None, None]);
    assert_eq!(associate(&tags, &file, &[]).tracks, [None]);
}
