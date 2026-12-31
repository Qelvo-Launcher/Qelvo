//! Theme pack import/export as safe zip archives.
//!
//! A theme pack only carries appearance settings (colors, background path,
//! fonts, motion preferences). It can never contain commands, scripts or
//! files outside the archive, so importing one cannot execute code. The zip
//! reader rejects path traversal, symlinks, oversized entries and unknown
//! members.

use crate::hash::atomic_write;
use crate::paths::safe_relative_path;
use crate::settings::AppearanceSettings;
use anyhow::{Context, Result, bail};
use std::io::{Read, Write};
use std::path::Path;

pub const THEME_PACK_ENTRY: &str = "qelvo-theme.json";
pub const MAX_THEME_PACK_ENTRY_BYTES: u64 = 64 * 1024;
pub const MAX_THEME_PACK_MEMBERS: usize = 8;

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ThemePack {
    pub schema_version: u32,
    pub name: String,
    pub appearance: AppearanceSettings,
}

impl ThemePack {
    pub fn from_appearance(name: impl Into<String>, appearance: &AppearanceSettings) -> Self {
        Self {
            schema_version: 1,
            name: name.into(),
            appearance: sanitize_appearance(appearance),
        }
    }
}

/// Clamp imported values to safe ranges and drop machine-specific theme pack
/// references so a pack cannot point at another pack recursively.
pub fn sanitize_appearance(input: &AppearanceSettings) -> AppearanceSettings {
    let mut out = input.clone();
    out.opacity = if out.opacity.is_finite() {
        out.opacity.clamp(0.2, 1.0)
    } else {
        1.0
    };
    out.text_scale = if out.text_scale.is_finite() {
        out.text_scale.clamp(0.5, 2.0)
    } else {
        1.0
    };
    out.theme_pack = None;
    out.font_family = out
        .font_family
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 128);
    out.log_font_family = out
        .log_font_family
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 128);
    out
}

fn is_symlink(entry: &zip::read::ZipFile<'_, std::fs::File>) -> bool {
    entry
        .unix_mode()
        .is_some_and(|mode| mode & 0o170000 == 0o120000)
}

pub fn import_theme_pack(path: &Path) -> Result<ThemePack> {
    let file = std::fs::File::open(path).with_context(|| {
        t!(
            "core.themepack.could_not_open_theme_pack",
            arg0 = (path.display())
        )
    })?;
    let mut archive =
        zip::ZipArchive::new(file).context(t!("core.themepack.theme_pack_is_not_a_valid"))?;
    if archive.is_empty() || archive.len() > MAX_THEME_PACK_MEMBERS {
        bail!(
            "{}",
            t!("core.themepack.invalid_number_of_theme_pack_members")
        );
    }
    let mut found: Option<Vec<u8>> = None;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().map(|n| n.into_owned()).map_err(|e| {
            anyhow::anyhow!(
                "{}",
                t!("core.themepack.invalid_theme_pack_entry_name", e = (e))
            )
        })?;
        if is_symlink(&entry) {
            bail!(
                "{}",
                t!(
                    "core.themepack.theme_pack_contains_a_symbolic_link",
                    name = (name)
                )
            );
        }
        let rel = safe_relative_path(name.trim_end_matches('/'))?;
        let normalized = rel.to_string_lossy().replace('\\', "/");
        if entry.is_dir() {
            continue;
        }
        if normalized != THEME_PACK_ENTRY {
            bail!(
                "{}",
                t!(
                    "core.themepack.theme_pack_contains_an_unknown_file",
                    name = (name)
                )
            );
        }
        if entry.size() > MAX_THEME_PACK_ENTRY_BYTES {
            bail!(
                "{}",
                t!("core.themepack.theme_pack_configuration_is_too_large")
            );
        }
        let mut bytes = Vec::new();
        entry
            .by_ref()
            .take(MAX_THEME_PACK_ENTRY_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_THEME_PACK_ENTRY_BYTES {
            bail!(
                "{}",
                t!("core.themepack.theme_pack_configuration_is_too_large")
            );
        }
        found = Some(bytes);
    }
    let bytes = found.context(t!("core.themepack.theme_pack_is_missing_qelvo_theme"))?;
    let mut pack: ThemePack = serde_json::from_slice(&bytes)
        .context(t!("core.themepack.invalid_theme_pack_configuration_format"))?;
    if pack.schema_version != 1 {
        bail!(
            "{}",
            t!(
                "core.themepack.unsupported_theme_pack_version",
                arg0 = (pack.schema_version)
            )
        );
    }
    pack.name = pack.name.trim().chars().take(64).collect();
    pack.appearance = sanitize_appearance(&pack.appearance);
    Ok(pack)
}

pub fn export_theme_pack(dest: &Path, pack: &ThemePack) -> Result<()> {
    let json = serde_json::to_vec_pretty(pack)?;
    if json.len() as u64 > MAX_THEME_PACK_ENTRY_BYTES {
        bail!(
            "{}",
            t!("core.themepack.theme_pack_configuration_is_too_large_2")
        );
    }
    let parent = dest
        .parent()
        .context(t!("core.themepack.theme_pack_export_path_has_no"))?;
    std::fs::create_dir_all(parent)?;
    let tmp = dest.with_extension("zip.tmp");
    {
        let file = std::fs::File::create(&tmp)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        zip.start_file(THEME_PACK_ENTRY, options)?;
        zip.write_all(&json)?;
        zip.finish()?;
    }
    let bytes = std::fs::read(&tmp)?;
    atomic_write(dest, &bytes)?;
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("qelvo-theme-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_export_import_and_clamp() {
        let dir = temp_dir("roundtrip");
        let appearance = AppearanceSettings {
            opacity: 5.0,
            text_scale: 99.0,
            ..Default::default()
        };
        let pack = ThemePack::from_appearance("测试包", &appearance);
        let dest = dir.join("theme.zip");
        export_theme_pack(&dest, &pack).unwrap();
        let loaded = import_theme_pack(&dest).unwrap();
        assert_eq!(loaded.name, "测试包");
        assert_eq!(loaded.appearance.opacity, 1.0);
        assert_eq!(loaded.appearance.text_scale, 2.0);
        assert!(loaded.appearance.theme_pack.is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_path_traversal_unknown_members_and_symlinks() {
        let dir = temp_dir("reject");
        // Traversal member name.
        let bad = dir.join("bad.zip");
        {
            let file = std::fs::File::create(&bad).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("../evil.json", opts).unwrap();
            zip.write_all(b"{}").unwrap();
            zip.finish().unwrap();
        }
        assert!(import_theme_pack(&bad).is_err());
        // Unknown member.
        let unknown = dir.join("unknown.zip");
        {
            let file = std::fs::File::create(&unknown).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file(THEME_PACK_ENTRY, opts).unwrap();
            zip.write_all(b"{}").unwrap();
            zip.start_file("run.sh", opts).unwrap();
            zip.write_all(b"echo hi").unwrap();
            zip.finish().unwrap();
        }
        assert!(import_theme_pack(&unknown).is_err());
        // Symlink entry.
        let symlink = dir.join("symlink.zip");
        {
            let file = std::fs::File::create(&symlink).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o120777);
            zip.start_file(THEME_PACK_ENTRY, opts).unwrap();
            zip.write_all(b"{}").unwrap();
            zip.finish().unwrap();
        }
        assert!(import_theme_pack(&symlink).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn theme_pack_carries_no_commands_only_appearance() {
        let appearance = AppearanceSettings::default();
        let json = serde_json::to_string(&ThemePack::from_appearance("x", &appearance)).unwrap();
        assert!(json.contains("appearance"));
        assert!(!json.contains("command"));
        assert!(!json.contains("pre_launch"));
    }
}
