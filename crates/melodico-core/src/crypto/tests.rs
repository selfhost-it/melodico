use std::fs;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use tempfile::TempDir;

use super::{Aad, DecryptError, MasterKey};

fn key(dir: &TempDir, bytes: &[u8; 32]) -> MasterKey {
    let file = dir.path().join(STANDARD.encode(bytes).replace('/', "_"));
    fs::write(&file, bytes).expect("a key file");
    MasterKey::load(Some(&file), dir.path()).expect("a key")
}

fn keys() -> (TempDir, MasterKey, MasterKey) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let one: [u8; 32] = std::array::from_fn(|i| 128 + u8::try_from(i).unwrap());
    let two = one.map(|b| b + 32);
    let (one, two) = (key(&dir, &one), key(&dir, &two));
    (dir, one, two)
}

fn aad() -> Aad {
    Aad::new("subsonic_keys", "key", 7)
}

/// `value` with the byte at `index` of its ciphertext changed.
fn tampered(value: &str, index: usize) -> String {
    let (head, ciphertext) = value.rsplit_once(':').unwrap();
    let mut bytes = STANDARD.decode(ciphertext).unwrap();
    bytes[index] ^= 1;
    format!("{head}:{}", STANDARD.encode(bytes))
}

#[test]
fn a_value_decrypts_back_to_its_plaintext() {
    let (_dir, key, _) = keys();
    let value = key.encrypt(b"sk-secret", &aad());
    assert!(value.starts_with("v1:82d86408:"), "{value}");
    assert!(!value.contains("sk-secret"), "{value}");
    assert_eq!(
        key.decrypt(&value, &aad()).unwrap().as_slice(),
        b"sk-secret"
    );
    let again = key.encrypt(b"sk-secret", &aad());
    assert_ne!(again, value, "every value gets a new nonce");
}

#[test]
fn a_changed_value_does_not_decrypt() {
    let (_dir, key, _) = keys();
    let value = key.encrypt(b"sk-secret", &aad());
    for index in [0, 8, 24] {
        let changed = tampered(&value, index);
        assert_eq!(key.decrypt(&changed, &aad()), Err(DecryptError::Invalid));
    }
    let (head, ciphertext) = value.rsplit_once(':').unwrap();
    let (prefix, _nonce) = head.rsplit_once(':').unwrap();
    let other_nonce = format!("{prefix}:{}:{ciphertext}", STANDARD.encode([0u8; 12]));
    for broken in [
        other_nonce.as_str(),
        "",
        "v1:82d86408",
        "v2:82d86408:AAAAAAAAAAAAAAAA:AAAA",
        "v1:82d86408:not base64:AAAA",
        &format!("{value}:more"),
    ] {
        assert_eq!(
            key.decrypt(broken, &aad()),
            Err(DecryptError::Invalid),
            "{broken}"
        );
    }
}

#[test]
fn a_value_moved_to_another_row_does_not_decrypt() {
    let (_dir, key, _) = keys();
    let value = key.encrypt(b"sk-secret", &aad());
    for other in [
        Aad::new("subsonic_keys", "key", 8),
        Aad::new("subsonic_keys", "label", 7),
        Aad::new("ai_providers", "key", 7),
    ] {
        assert_eq!(key.decrypt(&value, &other), Err(DecryptError::Invalid));
    }
}

#[test]
fn a_value_of_another_key_must_be_entered_again() {
    let (_dir, one, two) = keys();
    let value = one.encrypt(b"sk-secret", &aad());
    assert_eq!(two.decrypt(&value, &aad()), Err(DecryptError::OtherKey));
    // Even under the right id, the wrong key does not decrypt.
    let relabelled = value.replacen(one.id(), two.id(), 1);
    assert_eq!(two.decrypt(&relabelled, &aad()), Err(DecryptError::Invalid));
}

#[test]
fn a_lookup_value_depends_on_the_value_and_the_master_key() {
    let (_dir, one, two) = keys();
    let lookup = one.lookup(b"Abc123");
    assert_eq!(lookup.len(), 64, "{lookup}");
    assert!(lookup.bytes().all(|b| b.is_ascii_hexdigit()), "{lookup}");
    assert_eq!(one.lookup(b"Abc123"), lookup);
    assert_ne!(one.lookup(b"Abc124"), lookup);
    assert_ne!(two.lookup(b"Abc123"), lookup);
}
