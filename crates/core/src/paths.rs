//! Safe path resolution for untrusted manifest entries, archives and NBT data.
//!
//! Everything coming from a manifest, modpack, world archive or theme pack is
//! untrusted input. Paths must stay inside their base directory even in the
//! presence of `..`, absolute paths, Windows drive prefixes and symlinks.

use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf};

pub use crate::content::sanitize_file_name;

/// Validate a relative path from a manifest or archive entry and return it.
///
/// Absolute paths, drive/UNC prefixes, `..`, and empty paths are rejected.
/// `.` and empty segments are ignored. Both `/` and `\` are treated as
/// separators so a Windows-style traversal cannot slip through on Linux.
pub fn safe_relative_path(input: &str) -> Result<PathBuf> {
    if input.is_empty() || input.contains('\0') {
        bail!("非法文件路径：路径为空或包含空字节");
    }
    let normalized = input.replace('\\', "/");
    if normalized.starts_with('/') {
        bail!("非法文件路径：不允许绝对路径 `{input}`");
    }
    // Windows drive prefix or UNC path.
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        bail!("非法文件路径：不允许盘符路径 `{input}`");
    }
    let mut out = PathBuf::new();
    for segment in normalized.split('/') {
        match segment {
            "" | "." => continue,
            ".." => bail!("非法文件路径：不允许 `..` 路径穿越 `{input}`"),
            _ => out.push(segment),
        }
    }
    if out.as_os_str().is_empty() {
        bail!("非法文件路径：路径没有有效文件名 `{input}`");
    }
    Ok(out)
}

/// Join a safe relative path to `base` and confirm the result stays inside it.
///
/// Existing symlinks along the path are resolved and must stay inside the
/// canonical base. The final path itself must not be a symlink when it exists.
pub fn safe_join(base: &Path, relative: &str) -> Result<PathBuf> {
    let rel = safe_relative_path(relative)?;
    let base_abs = if base.exists() {
        base.canonicalize()
            .with_context(|| format!("无法解析目录 {}", base.display()))?
    } else {
        absolute_lexical(base)?
    };
    let mut current = base_abs.clone();
    let components: Vec<_> = rel.components().collect();
    for (index, comp) in components.iter().enumerate() {
        let Component::Normal(name) = comp else {
            bail!("非法文件路径 `{relative}`");
        };
        current.push(name);
        let is_last = index + 1 == components.len();
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = current
                    .canonicalize()
                    .with_context(|| format!("无法解析符号链接 {}", current.display()))?;
                if !target.starts_with(&base_abs) {
                    bail!("路径穿越：符号链接 {} 指向游戏目录之外", current.display());
                }
                if is_last {
                    bail!("拒绝写入符号链接路径 {}", current.display());
                }
                current = target;
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    if !current.starts_with(&base_abs) {
        bail!(
            "路径穿越：{} 不在 {} 内",
            current.display(),
            base_abs.display()
        );
    }
    Ok(current)
}

fn absolute_lexical(path: &Path) -> Result<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        for bad in [
            "../escape",
            "a/../../escape",
            "/etc/passwd",
            "\\Windows\\System32",
            "C:\\Windows\\x",
            "C:/Windows/x",
            "a/\0b",
            "",
            ".",
            "..",
            "a\\..\\..\\b",
        ] {
            assert!(safe_relative_path(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn accepts_regular_relative_paths() {
        assert_eq!(
            safe_relative_path("a/b/c.jar").unwrap(),
            PathBuf::from("a/b/c.jar")
        );
        assert_eq!(
            safe_relative_path("a\\b.jar").unwrap(),
            PathBuf::from("a/b.jar")
        );
        assert_eq!(safe_relative_path("./a/./b").unwrap(), PathBuf::from("a/b"));
    }

    #[test]
    fn safe_join_stays_in_base() {
        let base = std::env::temp_dir().join(format!("qelvo-path-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("sub")).unwrap();
        let joined = safe_join(&base, "sub/file.txt").unwrap();
        assert!(joined.starts_with(base.canonicalize().unwrap()));
        assert!(safe_join(&base, "../outside").is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn safe_join_rejects_escaping_symlink() {
        use std::os::unix::fs::symlink;
        let base = std::env::temp_dir().join(format!("qelvo-symlink-test-{}", std::process::id()));
        let outside =
            std::env::temp_dir().join(format!("qelvo-outside-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, base.join("link")).unwrap();
        assert!(safe_join(&base, "link/file.txt").is_err());
        let target = outside.join("target");
        std::fs::write(&target, b"x").unwrap();
        symlink(&target, base.join("file")).unwrap();
        assert!(safe_join(&base, "file").is_err());
        std::fs::remove_dir_all(&base).unwrap();
        std::fs::remove_dir_all(&outside).unwrap();
    }
}
