use std::fs;
use std::os::unix::fs::PermissionsExt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tempfile::TempDir;

use super::GENERATED;
use crate::config::{Config, Secret};
use crate::crypto::MasterKey;

/// Bytes 128 to 159: a raw key, not text.
const KEY: [u8; 32] = *b"\x80\x81\x82\x83\x84\x85\x86\x87\x88\x89\x8a\x8b\x8c\x8d\x8e\x8f\
                         \x90\x91\x92\x93\x94\x95\x96\x97\x98\x99\x9a\x9b\x9c\x9d\x9e\x9f";
/// The first 8 hex digits of the SHA-256 of `KEY`.
const KEY_ID: &str = "82d86408";

/// A `data_dir` with its `secrets/` folder, as `Config::check_dirs` leaves it.
fn data_dir() -> TempDir {
    let dir = tempfile::tempdir().expect("a temporary directory");
    fs::create_dir(dir.path().join("secrets")).expect("secrets/");
    dir
}

fn load_from(dir: &TempDir, name: &str, bytes: &[u8]) -> Result<MasterKey, String> {
    let file = dir.path().join(name);
    fs::write(&file, bytes).expect("a key file");
    MasterKey::load(Some(&file), dir.path())
}

#[test]
fn the_first_start_generates_a_private_key_and_later_starts_read_it() {
    let dir = data_dir();
    let first = MasterKey::load(None, dir.path()).expect("a generated key");
    let file = dir.path().join(GENERATED);
    let mode = fs::metadata(&file)
        .expect("the key file")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(first.id().len(), 8);
    let files = fs::read_dir(dir.path().join("secrets")).unwrap().count();
    assert_eq!(files, 1, "no temporary file is left behind");
    let again = MasterKey::load(None, dir.path()).expect("the same key");
    assert_eq!(again.id(), first.id());
}

#[test]
fn a_link_to_a_missing_key_stops_the_start_and_stays() {
    let dir = data_dir();
    let file = dir.path().join(GENERATED);
    std::os::unix::fs::symlink(dir.path().join("unmounted/master.key"), &file).expect("a link");
    let error = MasterKey::load(None, dir.path()).expect_err("no key behind the link");
    assert!(error.contains("master.key"), "{error}");
    let link = fs::symlink_metadata(&file).expect("the link");
    assert!(link.file_type().is_symlink(), "the link is not replaced");
}

#[test]
fn a_key_file_holds_raw_base64_or_hex_bytes() {
    let dir = data_dir();
    let raw = load_from(&dir, "raw", &KEY).expect("raw bytes");
    let base64 = load_from(
        &dir,
        "base64",
        format!("{}\n", STANDARD.encode(KEY)).as_bytes(),
    )
    .expect("base64");
    let hex = load_from(&dir, "hex", format!("{}\n", hex::encode(KEY)).as_bytes()).expect("hex");
    assert_eq!([raw.id(), base64.id(), hex.id()], [KEY_ID; 3]);
    assert!(
        !dir.path().join(GENERATED).exists(),
        "no key is generated when master_key_file is set"
    );
}

#[test]
fn a_key_of_the_wrong_length_stops_the_start_without_showing_it() {
    let dir = data_dir();
    let short = &KEY[..31];
    for bytes in [
        short.to_vec(),
        [&KEY[..], b"0"].concat(),
        hex::encode(short).into_bytes(),
        STANDARD.encode(short).into_bytes(),
        b"not a key at all, not even close to one".to_vec(),
        hex::encode(&KEY[..16]).into_bytes(),
        b"a password of 32 characters!!!!!".to_vec(),
    ] {
        let error = load_from(&dir, "key", &bytes).expect_err("a wrong key");
        assert!(
            error.ends_with("must hold 32 bytes, raw, base64 or hex"),
            "{error}"
        );
        assert!(!error.contains("8081"), "{error}");
    }
    let missing = MasterKey::load(Some(&dir.path().join("missing")), dir.path());
    assert!(missing.expect_err("no file").contains("missing"));
}

#[test]
fn the_key_can_be_given_in_the_environment_as_base64_or_hex() {
    let dir = data_dir();
    let mut config: Config =
        toml::from_str(&format!("data_dir = {:?}", dir.path())).expect("a configuration");
    for text in [STANDARD.encode(KEY), hex::encode(KEY)] {
        config.master_key = Some(Secret::new(text));
        let key = MasterKey::from_config(&config).expect("a key from the environment");
        assert_eq!(key.id(), KEY_ID);
    }
    assert!(!dir.path().join(GENERATED).exists(), "no key is generated");
    let raw = String::from_utf8_lossy(&KEY).into_owned();
    for wrong in ["a password of 32 characters!!!!!", raw.as_str()] {
        config.master_key = Some(Secret::new(wrong));
        let error = MasterKey::from_config(&config).expect_err("not a key");
        assert_eq!(
            error,
            "MELODICO_MASTER_KEY: must hold 32 bytes, base64 or hex"
        );
    }
}

#[test]
fn another_key_loads_with_another_id() {
    let dir = data_dir();
    let other = KEY.map(|b| b + 32);
    let other = load_from(&dir, "other", &other).expect("a key");
    assert_eq!(other.id(), "00e98867");
    assert_eq!(format!("{other:?}"), r#"MasterKey { id: "00e98867", .. }"#);
}
