//! Cryptographic hashing, verification and atomic file replacement.

use anyhow::{Context, Result, bail};
use sha1::Digest as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

pub type Sha1Digest = [u8; 20];
pub type Sha256Digest = [u8; 32];

pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn parse_sha1(text: &str) -> Result<Sha1Digest> {
    let text = text.trim();
    if text.len() != 40 {
        bail!("{}", t!("core.hash.sha_1_length_is_not_40", text = (text)));
    }
    let mut out = [0u8; 20];
    for (index, chunk) in text.as_bytes().chunks(2).enumerate() {
        let part = std::str::from_utf8(chunk)?;
        out[index] = u8::from_str_radix(part, 16)
            .with_context(|| t!("core.hash.invalid_sha_1_value", text = (text)))?;
    }
    Ok(out)
}

pub fn parse_sha256(text: &str) -> Result<Sha256Digest> {
    let text = text.trim();
    if text.len() != 64 {
        bail!(
            "{}",
            t!("core.hash.sha_256_length_is_not_64", text = (text))
        );
    }
    let mut out = [0u8; 32];
    for (index, chunk) in text.as_bytes().chunks(2).enumerate() {
        let part = std::str::from_utf8(chunk)?;
        out[index] = u8::from_str_radix(part, 16)
            .with_context(|| t!("core.hash.invalid_sha_256_value", text = (text)))?;
    }
    Ok(out)
}

/// Hash in-memory bytes with SHA-1 and return the lowercase hex digest.
pub fn sha1_bytes(bytes: &[u8]) -> String {
    let mut hasher = sha1::Sha1::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

/// Hash in-memory bytes with SHA-256 and return the lowercase hex digest.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let mut hasher = sha2::Sha256::new();
    hasher.update(bytes);
    hex(&hasher.finalize())
}

/// Hash a file with SHA-1 and return the lowercase hex digest.
pub fn sha1_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)
        .with_context(|| t!("core.hash.could_not_open", arg0 = (path.display())))?;
    let mut hasher = sha1::Sha1::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Hash a file with SHA-256 and return the lowercase hex digest.
pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::Digest as _;
    let mut file = File::open(path)
        .with_context(|| t!("core.hash.could_not_open", arg0 = (path.display())))?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex(&hasher.finalize()))
}

/// Verify an existing file against an optional SHA-1 and optional exact size.
/// Returns `Ok(true)` only when every supplied check passes.
pub fn verify_file(path: &Path, sha1: Option<&str>, size: Option<u64>) -> Result<bool> {
    if !path.is_file() {
        return Ok(false);
    }
    if let Some(expected_size) = size {
        let actual = std::fs::metadata(path)?.len();
        if actual != expected_size {
            return Ok(false);
        }
    }
    if let Some(expected) = sha1 {
        let normalized = expected.trim().to_ascii_lowercase();
        if parse_sha1(&normalized).is_err() {
            return Ok(false);
        }
        if sha1_file(path)? != normalized {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Verify a file and delete it when verification fails, so a corrupt file can
/// never be mistaken for a complete download.
pub fn verify_or_remove(path: &Path, sha1: Option<&str>, size: Option<u64>) -> Result<bool> {
    if verify_file(path, sha1, size)? {
        Ok(true)
    } else {
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        Ok(false)
    }
}

/// Atomically write `bytes` to `dest` through a temporary file in the same
/// directory. The temporary file is removed on failure.
pub fn atomic_write(dest: &Path, bytes: &[u8]) -> Result<()> {
    let parent = dest.parent().with_context(|| {
        t!(
            "core.hash.destination_has_no_parent_directory",
            arg0 = (dest.display())
        )
    })?;
    std::fs::create_dir_all(parent)?;
    let pid = std::process::id();
    let tmp = parent.join(format!(
        ".{}.{pid}.tmp",
        dest.file_name().and_then(|n| n.to_str()).unwrap_or("qelvo")
    ));
    let result = (|| -> Result<()> {
        let mut file = File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp, dest)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Rename `tmp` over `dest` atomically. If `dest` is on a different filesystem
/// (uncommon, since callers place temp files next to destinations), copies and
/// removes the temp file instead. Caller has already verified `tmp`.
pub fn commit_temp_file(tmp: &Path, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
            std::fs::copy(tmp, dest)?;
            std::fs::remove_file(tmp)?;
            Ok(())
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_of_known_content_matches() {
        let path = std::env::temp_dir().join(format!("qelvo-hash-{}.txt", std::process::id()));
        std::fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha1_file(&path).unwrap(),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert!(
            verify_file(
                &path,
                Some("a9993e364706816aba3e25717850c26c9cd0d89d"),
                Some(3)
            )
            .unwrap()
        );
        assert!(
            !verify_file(
                &path,
                Some("0000000000000000000000000000000000000000"),
                Some(3)
            )
            .unwrap()
        );
        assert!(
            !verify_file(
                &path,
                Some("a9993e364706816aba3e25717850c26c9cd0d89d"),
                Some(4)
            )
            .unwrap()
        );
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn verify_or_remove_deletes_corrupt_file() {
        let path = std::env::temp_dir().join(format!("qelvo-hash-bad-{}.txt", std::process::id()));
        std::fs::write(&path, b"not abc").unwrap();
        assert!(
            !verify_or_remove(
                &path,
                Some("a9993e364706816aba3e25717850c26c9cd0d89d"),
                None
            )
            .unwrap()
        );
        assert!(!path.exists());
    }

    #[test]
    fn parse_hashes_reject_wrong_input() {
        assert!(parse_sha1("xyz").is_err());
        assert!(parse_sha1(&"g".repeat(40)).is_err());
        assert!(parse_sha256("abcd").is_err());
    }

    #[test]
    fn atomic_write_replaces_without_leftover_temp() {
        let dir = std::env::temp_dir().join(format!("qelvo-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("file.txt");
        atomic_write(&dest, b"one").unwrap();
        atomic_write(&dest, b"two").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"two");
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
