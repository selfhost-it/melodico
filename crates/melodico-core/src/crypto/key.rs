//! The master key: given in `MELODICO_MASTER_KEY`, read from `master_key_file`, or generated at the
//! first start in `{data_dir}/secrets/master.key`.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use aes_gcm::{Aes256Gcm, KeyInit};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::MasterKey;
use crate::config::Config;

/// The key melodico generates, inside `data_dir`.
const GENERATED: &str = "secrets/master.key";

/// The most a key file is read: a key is at most 66 bytes of hex text.
const MAX_FILE: usize = 4096;

impl MasterKey {
    /// The key of `config`: `MELODICO_MASTER_KEY` (32 bytes as base64 or hex), else as `load`.
    pub fn from_config(config: &Config) -> Result<Self, String> {
        let Some(value) = &config.master_key else {
            return Self::load(config.master_key_file.as_deref(), &config.data_dir);
        };
        // Text only: 32 bytes of other characters are not taken for a raw key.
        let text = value.expose().trim();
        text.bytes()
            .all(|b| b.is_ascii_graphic())
            .then(|| parse(text.as_bytes()))
            .flatten()
            .map(|key| Self::new(&key))
            .ok_or_else(|| "MELODICO_MASTER_KEY: must hold 32 bytes, base64 or hex".to_owned())
    }

    /// The key in `master_key_file` if it is set. Otherwise the key in
    /// `{data_dir}/secrets/master.key`, generated at the first start. The error stops the start.
    pub fn load(master_key_file: Option<&Path>, data_dir: &Path) -> Result<Self, String> {
        let file = if let Some(file) = master_key_file {
            file.to_path_buf()
        } else {
            let file = data_dir.join(GENERATED);
            if generate(&file).map_err(|e| format!("{}: {e}", file.display()))? {
                tracing::warn!(
                    file = %file.display(),
                    "generated the master key: include this file in your backups, or the stored \
                     keys must be entered again"
                );
            }
            file
        };
        // At most 4 KiB, so that a wrong path such as /dev/urandom cannot fill the memory. The
        // capacity is enough, so the buffer is never moved and leaves no copy of the key behind.
        let mut bytes = Zeroizing::new(Vec::with_capacity(MAX_FILE));
        File::open(&file)
            .and_then(|f| f.take(MAX_FILE as u64).read_to_end(&mut bytes))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let key = parse(&bytes)
            .ok_or_else(|| format!("{}: must hold 32 bytes, raw, base64 or hex", file.display()))?;
        Ok(Self::new(&key))
    }

    fn new(key: &[u8; 32]) -> Self {
        let digest = Sha256::digest(key.as_slice());
        // A key of its own for the lookup values, so that no HMAC ever uses the AES key.
        let mut derive =
            <Hmac<Sha256> as KeyInit>::new_from_slice(key.as_slice()).expect("HMAC takes any key");
        derive.update(b"melodico lookup v1");
        let mut lookup = Zeroizing::new([0u8; 32]);
        lookup.copy_from_slice(&derive.finalize().into_bytes());
        Self {
            cipher: Aes256Gcm::new_from_slice(key.as_slice()).expect("a 32-byte key"),
            id: hex::encode(&digest[..4]),
            lookup,
        }
    }
}

/// Writes a new random key to `file`, open only to its owner, unless the file exists. True if it
/// wrote one. The key goes to a temporary file first and is renamed into place, so `file` never
/// holds part of a key, even after a full disk or a crash. Two first starts at the same moment on
/// one `data_dir` are not supported: they would share the database as well.
fn generate(file: &Path) -> io::Result<bool> {
    // Not `exists()`: a link to a key on a volume not mounted yet must stop the start, not be
    // replaced by a new key.
    match fs::symlink_metadata(file) {
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = Path::new(&tmp);
    let written = write_key(tmp).and_then(|()| fs::rename(tmp, file));
    if written.is_err() {
        fs::remove_file(tmp).ok();
    }
    written?;
    let dir = file.parent().unwrap_or(Path::new("."));
    File::open(dir)?.sync_all()?;
    Ok(true)
}

/// A new random key in `file` as base64 text, open only to its owner.
fn write_key(file: &Path) -> io::Result<()> {
    let mut out = File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(file)?;
    let mut key = Zeroizing::new([0u8; 32]);
    getrandom::fill(key.as_mut_slice()).map_err(io::Error::other)?;
    out.write_all(Zeroizing::new(STANDARD.encode(key.as_slice())).as_bytes())?;
    out.write_all(b"\n")?;
    out.sync_all()
}

/// The key in the bytes of a key file: 32 raw bytes, or 32 bytes as base64 or hex text.
fn parse(bytes: &[u8]) -> Option<Zeroizing<[u8; 32]>> {
    let mut key = Zeroizing::new([0u8; 32]);
    // 32 characters of text, such as `openssl rand -hex 16` or a password, are not a raw key.
    let text = bytes
        .iter()
        .all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace());
    if bytes.len() == 32 && !text {
        key.copy_from_slice(bytes);
        return Some(key);
    }
    let text = bytes.trim_ascii();
    if text.len() == 64 {
        // Straight into the key: `hex::decode` grows a vector and leaves copies behind.
        hex::decode_to_slice(text, key.as_mut_slice()).ok()?;
    } else {
        let decoded = Zeroizing::new(STANDARD.decode(text).ok()?);
        (decoded.len() == 32).then(|| key.copy_from_slice(&decoded))?;
    }
    Some(key)
}

#[cfg(test)]
mod tests;
