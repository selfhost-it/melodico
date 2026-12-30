use super::*;
use serde_json::json;

const PARTIAL: &[u8] = include_bytes!("../../../../docs/collection/examples/partial.json");
const FULL: &[u8] = include_bytes!("../../../../docs/collection/examples/album.json");

#[test]
fn public_examples_round_trip_and_keep_provenance() {
    for input in [
        FULL,
        include_bytes!("../../../../docs/collection/examples/discs.json"),
        include_bytes!("../../../../docs/collection/examples/compilation.json"),
    ] {
        let doc = read_album(input).unwrap();
        let bytes = encode_album(&doc).unwrap();
        assert_eq!(doc, read_album(&bytes).unwrap());
        assert_eq!(bytes, encode_album(&doc).unwrap());
    }
    let doc = read_album(FULL).unwrap();
    assert_eq!(doc["album"]["year"]["source"], "deezer");
    assert_eq!(doc["album"]["genres"]["source"], "manual");
    assert_eq!(doc["tracks"][0]["title"]["source"], "tags");
}

#[test]
fn reading_preserves_version_and_only_explicit_encoding_upgrades() {
    let mut original = read_album(PARTIAL).unwrap();
    original["album"]["updatedAt"] = json!("2026-03-04T15:40:00Z");
    let new = read_album(&encode_album(&original).unwrap()).unwrap();
    assert_eq!(original["schemaVersion"], 1);
    original["schemaVersion"] = ALBUM_VERSION.into();
    assert_eq!(new, original);
}

#[test]
fn reject_invalid_documents_as_a_whole() {
    let mut d = read_album(FULL).unwrap();
    d["tracks"][0]["year"] = json!({"value":"no","source":"manual"});
    assert_eq!(
        encode_album(&d),
        Err(Error::InvalidField {
            path: "/tracks/0/year/value".into(),
            expected: "integer".into(),
            found: Some("string")
        })
    );
    d["schemaVersion"] = json!(999);
    assert_eq!(encode_album(&d), Err(Error::UnsupportedVersion(999)));
    assert_eq!(read_album(b"{"), Err(Error::InvalidJson));
    assert_eq!(read_album(&vec![0; MAX_BYTES + 1]), Err(Error::TooLarge));
    let mut deep = json!(null);
    for _ in 0..18 {
        deep = json!([deep]);
    }
    assert_eq!(validate_album(&deep), Err(Error::TooComplex));
}

#[test]
fn attachments_and_tracks_must_stay_inside_the_folder() {
    let mut doc = read_album(FULL).unwrap();
    for path in [
        "../cover.jpg",
        "CD1/../../track.flac",
        "/etc/passwd",
        "./name",
        "C:\\private",
        "//server/share",
        "a//b",
        "a/..",
        "https://example.invalid/x",
    ] {
        doc["cover"]["path"] = json!(path);
        assert!(validate_album(&doc).is_err(), "{path}");
    }
}

#[test]
fn unknown_fields_and_remote_references_never_reach_output() {
    for name in ["$schema", "$ref", "myRating", "/home/private/notes"] {
        let mut d = read_album(FULL).unwrap();
        d[name] = json!("https://private.invalid/secret");
        let bytes = serde_json::to_vec(&d).unwrap();
        let err = read_album(&bytes).unwrap_err();
        assert_eq!(encode_album(&d), Err(err.clone()));
        assert!(!format!("{err:?}").contains("private"));
        assert!(!err.to_string().contains("secret"));
    }
    let mut d = read_album(FULL).unwrap();
    d["tracks"][0]["titel"] = json!("private");
    assert_eq!(
        validate_album(&d),
        Err(invalid("/tracks/0/titel", "a declared property"))
    );
}

#[test]
fn portable_examples_do_not_identify_the_machine_or_listener() {
    for input in [
        FULL,
        PARTIAL,
        include_bytes!("../../../../docs/collection/examples/discs.json"),
        include_bytes!("../../../../docs/collection/examples/compilation.json"),
    ] {
        let doc = read_album(input).unwrap();
        let text = String::from_utf8(encode_album(&doc).unwrap()).unwrap();
        for token in [
            "http:",
            "https:",
            "$schema",
            "$ref",
            "/home/",
            "username",
            "lastPlayed",
            "password",
            "localhost",
            "installationId",
        ] {
            assert!(!text.contains(token), "{token}");
        }
    }
}

#[test]
fn runtime_validation_agrees_with_bundled_schemas_on_closed_objects() {
    for (input, validator) in [(PARTIAL, &*ALBUM_V1), (FULL, &*ALBUM_V2)] {
        let mut doc = read_album(input).unwrap();
        for key in ["myRating", "hostname", "account", "settings"] {
            doc["album"][key] = json!("private");
            assert!(!validator.is_valid(&doc));
            assert!(validate_album(&doc).is_err());
            doc["album"].as_object_mut().unwrap().remove(key);
            assert!(validator.is_valid(&doc));
        }
    }
}

#[test]
fn duplicate_names_cannot_hide_a_future_version_or_invalid_data() {
    for document in [
        r#"{"format":"melodico","schemaVersion":999,"schemaVersion":1,"type":"album","album":{}}"#,
        r#"{"format":"melodico","schemaVersion":1,"type":"album","album":{"title":"oops","title":{"source":"tags","value":"Glass"}}}"#,
        r#"{"format":"melodico","schemaVersion":1,"type":"album","album":{}} {}"#,
    ] {
        assert_eq!(read_album(document.as_bytes()), Err(Error::InvalidJson));
    }
}

#[test]
fn relative_titles_and_calendar_dates_are_checked_without_normalizing_names() {
    let mut doc = read_album(FULL).unwrap();
    doc["tracks"][0]["path"] = json!("01 - Nocturne: I.flac");
    for date in ["2025", "2024-12", "2024-02-29", "2000-02-29", "1998-01-31"] {
        doc["album"]["releaseDate"] = json!({"source":"manual","value":date});
        validate_album(&doc).unwrap();
    }
    for date in ["2026-99-99", "2025-02-29", "1900-02-29", "2007-04-31"] {
        doc["album"]["releaseDate"]["value"] = json!(date);
        assert!(validate_album(&doc).is_err(), "{date}");
    }
}

#[test]
fn one_portable_profile_per_album_keeps_guests_separate() {
    let mut doc = read_album(FULL).unwrap();
    let artist = &doc["artist"];
    assert_eq!(artist["name"]["value"], doc["album"]["artists"]["value"][0]);
    assert_eq!(artist["biography"]["source"], "manual");
    assert_eq!(artist["deezerId"]["source"], "deezer");
    assert_ne!(artist["updatedAt"], artist["photo"]["updatedAt"]);
    assert_ne!(artist["updatedAt"], doc["album"]["updatedAt"]);
    assert_eq!(doc["tracks"][0]["guests"]["value"][0], "Saffron Tide");
    assert!(!artist.to_string().contains("Saffron Tide"));
    let mut other = doc.clone();
    other["artist"]["id"] = json!("02712537-abce-454a-a0ff-9abcdeffedcb");
    validate_album(&other).unwrap();
    assert_ne!(artist["id"], other["artist"]["id"]);
    for key in ["id", "otherAlbums", "photo", "biography", "genres"] {
        let mut bad = doc.clone();
        bad["artist"][key] = json!(17);
        assert!(encode_album(&bad).is_err());
    }
    doc.as_object_mut().unwrap().remove("artist");
    validate_album(&doc).unwrap();
    let compilation = read_album(include_bytes!(
        "../../../../docs/collection/examples/compilation.json"
    ))
    .unwrap();
    assert!(compilation.get("artist").is_none());
    assert_ne!(
        compilation["tracks"][0]["artists"],
        compilation["tracks"][1]["artists"]
    );
}

#[test]
fn book_examples_are_closed_and_preserve_distinct_dates_and_positions() {
    for input in [
        include_bytes!("../../../../docs/collection/examples/audiobook.json").as_slice(),
        include_bytes!("../../../../docs/collection/examples/audiobook-files.json"),
    ] {
        let mut d = read_audiobook(input).unwrap();
        assert_ne!(d["audiobook"]["updatedAt"], d["cover"]["updatedAt"]);
        let bytes = encode_audiobook(&d).unwrap();
        assert_eq!(read_audiobook(&bytes).unwrap(), d);
        assert!(read_album(&bytes).is_err());
        let end = d["files"].as_array().unwrap().last().unwrap();
        let chapter = end["chapters"].as_array().unwrap().last().unwrap();
        assert_eq!(
            chapter["startMs"] == chapter["fileOffsetMs"],
            d["files"].as_array().unwrap().len() == 1
        );
        for path in [
            "../book",
            "/a.mp3",
            "other/book.mp3",
            "http://private.invalid",
        ] {
            let mut other = d.clone();
            other["files"][0]["path"] = json!(path);
            assert!(validate_audiobook(&other).is_err());
        }
        for field in [
            "username", "id", "favorite", "progress", "bookmark", "password",
        ] {
            d["files"][0]["chapters"][0][field] = json!("sensitive");
            assert_eq!(
                encode_audiobook(&d),
                Err(invalid(
                    &format!("/files/0/chapters/0/{field}"),
                    "a declared property"
                ))
            );
            d["files"][0]["chapters"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
        }
        d["schemaVersion"] = json!(2);
        assert_eq!(encode_audiobook(&d), Err(Error::UnsupportedVersion(2)));
    }
}
