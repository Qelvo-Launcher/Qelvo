//! Java installation detection, version selection and Mojang runtime download.

use crate::download::DownloadItem;
use crate::hash::atomic_write;
use crate::paths::safe_relative_path;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const JAVA_RUNTIME_MANIFEST_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct JavaInstallation {
    pub path: PathBuf,
    pub version_string: String,
    pub major_version: u32,
    pub vendor: String,
    pub arch: String,
    pub source: String,
    #[serde(default)]
    pub disabled: bool,
    /// Whether a `javac` launcher exists next to this runtime's `java`.
    #[serde(default)]
    pub is_jdk: bool,
}

/// Parse a Java version string (`17.0.8`, `1.8.0_392`, `21-ea`, `25.0.1`) into
/// its major version. Java 8 and older use the `1.x` prefix.
pub fn parse_java_major(version: &str) -> Option<u32> {
    let trimmed = version.trim().trim_matches('"');
    let first = trimmed.split(['.', '_', '-', '+']).next()?;
    let first_num: u32 = first.parse().ok()?;
    if first_num == 1 {
        let second = trimmed.split('.').nth(1)?;
        let second_num: u32 = second.parse().ok()?;
        Some(second_num)
    } else if first_num > 0 {
        Some(first_num)
    } else {
        None
    }
}

/// Parse the output of `java -version` (written to stderr by HotSpot).
pub fn parse_java_version_output(output: &str) -> Option<(String, u32, String)> {
    let mut version = None;
    let mut vendor = String::new();
    for line in output.lines() {
        let lower = line.to_ascii_lowercase();
        if version.is_none()
            && (lower.contains("version \"") || lower.contains("openjdk"))
            && let Some(start) = line.find('"')
            && let Some(end) = line[start + 1..].find('"')
        {
            version = Some(line[start + 1..start + 1 + end].to_string());
        }
        if lower.contains("runtime environment") {
            vendor = line
                .split("Runtime Environment")
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            if vendor.is_empty() {
                vendor = line.trim().to_string();
            }
        }
    }
    let version = version?;
    let major = parse_java_major(&version)?;
    if vendor.is_empty() {
        vendor = crate::t!("core.java.unknown_vendor");
    }
    Some((version, major, vendor))
}

/// Probe a Java executable by running `java -version`. This never launches a shell.
pub fn probe_java(path: &Path, source: &str) -> Option<JavaInstallation> {
    let executable = resolve_java_executable(path)?;
    let output = Command::new(&executable).arg("-version").output().ok()?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let (version_string, major_version, vendor) = parse_java_version_output(&text)?;
    let is_jdk = executable
        .parent()
        .map(|bin| {
            let javac = if cfg!(windows) { "javac.exe" } else { "javac" };
            bin.join(javac).is_file()
        })
        .unwrap_or(false);
    Some(JavaInstallation {
        path: executable,
        version_string,
        major_version,
        vendor,
        arch: host_java_arch().to_string(),
        source: source.to_string(),
        disabled: false,
        is_jdk,
    })
}

fn resolve_java_executable(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    // If given a home directory, look for bin/java(.exe).
    let candidate = if cfg!(windows) {
        path.join("bin").join("java.exe")
    } else {
        path.join("bin").join("java")
    };
    candidate.is_file().then_some(candidate)
}

fn host_java_arch() -> &'static str {
    #[cfg(target_arch = "x86_64")]
    {
        "x86_64"
    }
    #[cfg(target_arch = "x86")]
    {
        "x86"
    }
    #[cfg(target_arch = "aarch64")]
    {
        "aarch64"
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")))]
    {
        "unknown"
    }
}

/// Collect candidate Java executables from JAVA_HOME, PATH and common install
/// directories. Missing or broken candidates are ignored.
pub fn detect_java_installations() -> Vec<JavaInstallation> {
    let mut candidates: Vec<(PathBuf, String)> = Vec::new();
    if let Some(java_home) = std::env::var_os("JAVA_HOME") {
        let home = PathBuf::from(java_home);
        let exe = if cfg!(windows) {
            home.join("bin/java.exe")
        } else {
            home.join("bin/java")
        };
        candidates.push((exe, "JAVA_HOME".into()));
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let exe = dir.join(if cfg!(windows) { "java.exe" } else { "java" });
            if exe.is_file() {
                candidates.push((exe, "PATH".into()));
            }
        }
    }
    for dir in common_java_dirs() {
        collect_java_dirs_in(&dir, &mut candidates);
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for (path, source) in candidates {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !seen.insert(canonical.clone()) {
            continue;
        }
        if let Some(install) = probe_java(&canonical, &source) {
            let key = install
                .path
                .canonicalize()
                .unwrap_or_else(|_| install.path.clone());
            if seen.iter().any(|p| {
                p == &key
                    && result
                        .iter()
                        .any(|i: &JavaInstallation| i.path == install.path)
            }) {
                continue;
            }
            result.push(install);
        }
    }
    result.sort_by_key(|j| (j.major_version, j.path.clone()));
    result
}

fn common_java_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "linux")]
    {
        for p in [
            "/usr/lib/jvm",
            "/usr/lib64/jvm",
            "/usr/java",
            "/opt/java",
            "/opt/jdk",
        ] {
            dirs.push(PathBuf::from(p));
        }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            dirs.push(home.join(".sdkman/candidates/java"));
            dirs.push(home.join(".jdks"));
            dirs.push(home.join(".gradle/jdks"));
        }
    }
    #[cfg(target_os = "macos")]
    {
        dirs.push(PathBuf::from("/Library/Java/JavaVirtualMachines"));
        if let Some(home) = std::env::var_os("HOME") {
            dirs.push(PathBuf::from(home).join("Library/Java/JavaVirtualMachines"));
        }
    }
    #[cfg(target_os = "windows")]
    {
        for env_key in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(env_key) {
                let base = PathBuf::from(base);
                dirs.push(base.join("Java"));
                dirs.push(base.join("Eclipse Adoptium"));
                dirs.push(base.join("AdoptOpenJDK"));
                dirs.push(base.join("Zulu"));
                dirs.push(base.join("Microsoft"));
            }
        }
    }
    dirs
}

fn collect_java_dirs_in(root: &Path, out: &mut Vec<(PathBuf, String)>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let exe = if cfg!(windows) {
            path.join("bin/java.exe")
        } else if cfg!(target_os = "macos") {
            path.join("Contents/Home/bin/java")
        } else {
            path.join("bin/java")
        };
        if exe.is_file() {
            out.push((exe, t!("core.java.directory", arg0 = (root.display()))));
        }
    }
}

fn java_path_key(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Merge freshly detected installations into the persisted list. Existing
/// records win for `source` and `disabled` so manually added and downloaded
/// runtimes survive a refresh, while detected metadata refreshes entries at
/// the same path. Disabled records are kept even if the binary is currently
/// missing so they can still be restored or removed from disabled management.
pub fn merge_java_installations(
    existing: Vec<JavaInstallation>,
    detected: Vec<JavaInstallation>,
) -> Vec<JavaInstallation> {
    let detected_by_key: std::collections::HashMap<PathBuf, &JavaInstallation> = detected
        .iter()
        .map(|item| (java_path_key(&item.path), item))
        .collect();
    let mut result: Vec<JavaInstallation> = Vec::new();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();

    for mut item in existing {
        let key = java_path_key(&item.path);
        if !item.disabled && !item.path.exists() {
            continue;
        }
        if !seen.insert(key.clone()) {
            if item.disabled
                && let Some(existing_item) = result
                    .iter_mut()
                    .find(|candidate| java_path_key(&candidate.path) == key)
            {
                existing_item.disabled = true;
            }
            continue;
        }
        if !item.disabled
            && let Some(fresh) = detected_by_key.get(&key)
        {
            item.version_string = fresh.version_string.clone();
            item.major_version = fresh.major_version;
            item.vendor = fresh.vendor.clone();
            item.arch = fresh.arch.clone();
            item.is_jdk = fresh.is_jdk;
        }
        result.push(item);
    }

    for item in detected {
        let key = java_path_key(&item.path);
        if seen.insert(key) {
            result.push(item);
        }
    }
    result.sort_by_key(|j| (j.major_version, j.path.clone()));
    result
}

/// Prefer exactly the required major version; otherwise the smallest version
/// greater than required; finally the newest available below it. This follows
/// `javaVersion.majorVersion` from the version JSON without hard-coded mappings.
pub fn select_java(
    installations: &[JavaInstallation],
    required_major: u32,
) -> Option<&JavaInstallation> {
    let enabled: Vec<&JavaInstallation> = installations.iter().filter(|j| !j.disabled).collect();
    if let Some(exact) = enabled.iter().find(|j| j.major_version == required_major) {
        return Some(exact);
    }
    if let Some(newer) = enabled
        .iter()
        .filter(|j| j.major_version > required_major)
        .min_by_key(|j| j.major_version)
    {
        return Some(newer);
    }
    enabled
        .iter()
        .filter(|j| j.major_version < required_major)
        .max_by_key(|j| j.major_version)
        .copied()
}

/// Platform key used by Mojang's Java runtime manifest.
pub fn java_runtime_platform_key() -> &'static str {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        "linux"
    }
    #[cfg(all(target_os = "linux", target_arch = "x86"))]
    {
        "linux-i386"
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        "mac-os-arm64"
    }
    #[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
    {
        "mac-os"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        "windows-x64"
    }
    #[cfg(all(target_os = "windows", target_arch = "x86"))]
    {
        "windows-x86"
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        "windows-arm64"
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        "linux"
    }
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeManifestEntry {
    #[serde(default)]
    availability: Option<RuntimeAvailability>,
    manifest: RuntimeManifestFile,
    #[serde(default)]
    version: Option<RuntimeVersion>,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeAvailability {
    #[serde(default)]
    progress: u32,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeManifestFile {
    sha1: String,
    #[allow(dead_code)]
    size: u64,
    url: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeVersion {
    #[serde(default)]
    name: String,
    #[serde(default)]
    released: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JavaRuntimeManifest {
    pub component: String,
    pub version_name: String,
    pub platform: String,
    pub manifest_url: String,
    pub manifest_sha1: String,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeFilesManifest {
    files: std::collections::BTreeMap<String, RuntimeFile>,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeFile {
    #[serde(rename = "type")]
    file_type: String,
    #[serde(default)]
    downloads: Option<RuntimeDownloads>,
    #[serde(default)]
    executable: bool,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeDownloads {
    #[serde(default)]
    raw: Option<RuntimeDownload>,
}

#[derive(Clone, Debug, Deserialize)]
struct RuntimeDownload {
    sha1: String,
    size: u64,
    url: String,
}

#[derive(Clone, Debug)]
pub enum RuntimeFileAction {
    SetExecutable(PathBuf),
    Link { path: PathBuf, target: PathBuf },
}

#[derive(Clone, Debug)]
pub struct JavaRuntimePlan {
    pub runtime: JavaRuntimeManifest,
    pub downloads: Vec<DownloadItem>,
    pub actions: Vec<RuntimeFileAction>,
}

/// Parse the `all.json` runtime listing and select a component for the host platform.
pub fn select_runtime_from_all(
    all_json: &serde_json::Value,
    component: &str,
    platform: &str,
) -> Result<JavaRuntimeManifest> {
    let entries = all_json
        .get(platform)
        .and_then(|p| p.get(component))
        .and_then(|c| c.as_array())
        .with_context(|| {
            t!(
                "core.java.java_runtime_manifest_has_no",
                platform = (platform),
                component = (component)
            )
        })?;
    let entry: RuntimeManifestEntry =
        serde_json::from_value(entries.first().cloned().with_context(|| {
            t!(
                "core.java.runtime_list_for_is_empty",
                platform = (platform),
                component = (component)
            )
        })?)?;
    if let Some(availability) = entry.availability
        && availability.progress < 100
    {
        bail!(
            "{}",
            t!(
                "core.java.runtime_is_unavailable_on_platform_progress",
                component = (component),
                platform = (platform),
                arg0 = (availability.progress)
            )
        );
    }
    Ok(JavaRuntimeManifest {
        component: component.to_string(),
        version_name: entry
            .version
            .as_ref()
            .map(|v| v.name.clone())
            .unwrap_or_default(),
        platform: platform.to_string(),
        manifest_url: entry.manifest.url,
        manifest_sha1: entry.manifest.sha1,
        // Keep size/date in debug form via version_name; size is checked when downloading.
    }
    .with_release(
        entry
            .version
            .as_ref()
            .map(|v| v.released.clone())
            .unwrap_or_default(),
    ))
}

impl JavaRuntimeManifest {
    fn with_release(self, _released: String) -> Self {
        self
    }
}

/// Fetch Mojang's runtime listing (`all.json`).
pub async fn fetch_java_runtime_all(client: &reqwest::Client) -> Result<serde_json::Value> {
    let response = client
        .get(JAVA_RUNTIME_MANIFEST_URL)
        .send()
        .await
        .context(t!("core.java.could_not_fetch_the_mojang_java"))?
        .error_for_status()
        .context(t!("core.java.mojang_java_runtime_manifest_returned_an"))?;
    response
        .json()
        .await
        .context(t!("core.java.could_not_parse_the_java_runtime"))
}

/// Fetch and verify a runtime component manifest JSON.
pub async fn fetch_runtime_files_manifest(
    client: &reqwest::Client,
    runtime: &JavaRuntimeManifest,
) -> Result<serde_json::Value> {
    let bytes = client
        .get(&runtime.manifest_url)
        .send()
        .await
        .context(t!("core.java.could_not_download_the_java_runtime"))?
        .error_for_status()?
        .bytes()
        .await?;
    use sha1::Digest as _;
    let actual = crate::hash::hex(&sha1::Sha1::digest(&bytes));
    if !actual.eq_ignore_ascii_case(&runtime.manifest_sha1) {
        bail!("{}", t!("core.java.java_runtime_component_manifest_sha_1"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

/// Resolve a runtime symlink target relative to the link's own directory.
/// Mojang manifests describe sibling links as `../java.base/...`, so `..` is
/// allowed when it stays inside the runtime root but never above it.
fn resolve_runtime_link_target(link_rel: &Path, target_text: &str) -> Result<PathBuf> {
    if target_text.is_empty() || target_text.contains('\0') {
        bail!("{}", t!("core.java.java_runtime_link_points_outside_the"));
    }
    let normalized = target_text.replace('\\', "/");
    let bytes = normalized.as_bytes();
    if normalized.starts_with('/')
        || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
    {
        bail!("{}", t!("core.java.java_runtime_link_points_outside_the"));
    }
    let mut out = PathBuf::new();
    if let Some(parent) = link_rel.parent() {
        for component in parent.components() {
            if let std::path::Component::Normal(part) = component {
                out.push(part);
            }
        }
    }
    for segment in normalized.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                if !out.pop() {
                    bail!("{}", t!("core.java.java_runtime_link_points_outside_the"));
                }
            }
            _ => out.push(segment),
        }
    }
    if out.as_os_str().is_empty() {
        bail!("{}", t!("core.java.java_runtime_link_points_outside_the"));
    }
    Ok(out)
}

/// Build downloads and post-actions for a Java runtime component under
/// `runtime_dir`. Rejects unsafe file names and symlink targets escaping it.
pub fn build_runtime_plan(
    runtime: &JavaRuntimeManifest,
    files_json: &serde_json::Value,
    runtime_dir: &Path,
) -> Result<JavaRuntimePlan> {
    let manifest: RuntimeFilesManifest = serde_json::from_value(files_json.clone())?;
    let mut downloads = Vec::new();
    let mut actions = Vec::new();
    for (name, entry) in &manifest.files {
        let rel = safe_relative_path(name)?;
        let dest = runtime_dir.join(&rel);
        match entry.file_type.as_str() {
            "directory" => continue,
            "file" => {
                let raw = entry
                    .downloads
                    .as_ref()
                    .and_then(|d| d.raw.as_ref())
                    .with_context(|| {
                        t!("core.java.java_runtime_file_is_missing_a", name = (name))
                    })?;
                downloads.push(
                    DownloadItem::new(raw.url.clone(), dest.clone(), raw.sha1.clone())
                        .with_size(raw.size)
                        .with_label(t!("core.java.java_runtime", name = (name))),
                );
                if entry.executable {
                    actions.push(RuntimeFileAction::SetExecutable(dest));
                }
            }
            "link" => {
                let target_text = entry.target.as_deref().with_context(|| {
                    t!("core.java.java_runtime_link_is_missing_a", name = (name))
                })?;
                let target_rel = resolve_runtime_link_target(&rel, target_text)?;
                actions.push(RuntimeFileAction::Link {
                    path: dest,
                    target: runtime_dir.join(target_rel),
                });
            }
            other => bail!(
                "{}",
                t!(
                    "core.java.java_runtime_manifest_contains_an_unsupported",
                    other = (other),
                    name = (name)
                )
            ),
        }
    }
    Ok(JavaRuntimePlan {
        runtime: runtime.clone(),
        downloads,
        actions,
    })
}

/// Apply executable permissions and create safe symlinks after download.
pub fn apply_runtime_actions(runtime_dir: &Path, actions: &[RuntimeFileAction]) -> Result<()> {
    for action in actions {
        match action {
            RuntimeFileAction::SetExecutable(path) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mut perms = std::fs::metadata(path)?.permissions();
                    perms.set_mode(0o755);
                    std::fs::set_permissions(path, perms)?;
                }
                #[cfg(not(unix))]
                let _ = path;
            }
            RuntimeFileAction::Link { path, target } => {
                if !target.starts_with(runtime_dir) {
                    bail!("{}", t!("core.java.java_runtime_link_points_outside_the"));
                }
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                let _ = std::fs::remove_file(path);
                #[cfg(unix)]
                {
                    let relative = pathdiff(target, path);
                    std::os::unix::fs::symlink(relative, path)?;
                }
                #[cfg(windows)]
                {
                    let _ = target;
                }
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn pathdiff(target: &Path, link: &Path) -> PathBuf {
    let link_parent = link.parent().unwrap_or(Path::new("/"));
    if let (Ok(t), Ok(l)) = (target.canonicalize(), link_parent.canonicalize())
        && let Ok(stripped) = t.strip_prefix(&l)
    {
        return stripped.to_path_buf();
    }
    target.to_path_buf()
}

/// Persist the list of Java installations to a JSON file.
pub fn save_java_list(path: &Path, installs: &[JavaInstallation]) -> Result<()> {
    atomic_write(path, &serde_json::to_vec_pretty(installs)?)
}

pub fn load_java_list(path: &Path) -> Result<Vec<JavaInstallation>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_slice(&std::fs::read(path)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_java_version_numbers() {
        assert_eq!(parse_java_major("17.0.8"), Some(17));
        assert_eq!(parse_java_major("1.8.0_392"), Some(8));
        assert_eq!(parse_java_major("21-ea"), Some(21));
        assert_eq!(parse_java_major("25.0.1"), Some(25));
        assert_eq!(parse_java_major("garbage"), None);
    }

    #[test]
    fn parses_openjdk_and_oracle_version_output() {
        let openjdk = "openjdk version \"21.0.2\" 2024-01-16\nOpenJDK Runtime Environment (build 21.0.2+13)\nOpenJDK 64-Bit Server VM";
        let (v, m, vendor) = parse_java_version_output(openjdk).unwrap();
        assert_eq!(v, "21.0.2");
        assert_eq!(m, 21);
        assert!(vendor.contains("OpenJDK"));
        let oracle =
            "java version \"1.8.0_392\"\nJava(TM) SE Runtime Environment (build 1.8.0_392-b08)";
        let (v, m, vendor) = parse_java_version_output(oracle).unwrap();
        assert_eq!(v, "1.8.0_392");
        assert_eq!(m, 8);
        assert!(vendor.contains("Java"));
    }

    #[test]
    fn selects_version_from_manifest_requirement() {
        let installs = vec![
            JavaInstallation {
                path: "/jdk8/bin/java".into(),
                version_string: "1.8.0_392".into(),
                major_version: 8,
                vendor: "OpenJDK".into(),
                arch: "x86_64".into(),
                source: "test".into(),
                disabled: false,
                is_jdk: false,
            },
            JavaInstallation {
                path: "/jdk17/bin/java".into(),
                version_string: "17.0.8".into(),
                major_version: 17,
                vendor: "OpenJDK".into(),
                arch: "x86_64".into(),
                source: "test".into(),
                disabled: false,
                is_jdk: false,
            },
            JavaInstallation {
                path: "/jdk21/bin/java".into(),
                version_string: "21.0.2".into(),
                major_version: 21,
                vendor: "OpenJDK".into(),
                arch: "x86_64".into(),
                source: "test".into(),
                disabled: false,
                is_jdk: false,
            },
        ];
        assert_eq!(select_java(&installs, 17).unwrap().major_version, 17);
        assert_eq!(select_java(&installs, 16).unwrap().major_version, 17);
        assert_eq!(select_java(&installs, 8).unwrap().major_version, 8);
        assert_eq!(select_java(&installs, 25).unwrap().major_version, 21);
        let mut disabled = installs.clone();
        disabled[1].disabled = true;
        assert_eq!(select_java(&disabled, 17).unwrap().major_version, 21);
    }

    #[test]
    fn parses_runtime_listing_and_plan_rejects_traversal() {
        let all = serde_json::json!({
            "linux": {
                "java-runtime-gamma": [{
                    "availability": {"group": 0, "progress": 100},
                    "manifest": {"sha1": "abc", "size": 10, "url": "https://example.invalid/manifest.json"},
                    "version": {"name": "17.0.8", "released": "2023-01-01T00:00:00+00:00"}
                }]
            }
        });
        let runtime = select_runtime_from_all(&all, "java-runtime-gamma", "linux").unwrap();
        assert_eq!(runtime.version_name, "17.0.8");
        assert_eq!(runtime.manifest_sha1, "abc");
        assert!(select_runtime_from_all(&all, "java-runtime-gamma", "windows-x64").is_err());

        let files = serde_json::json!({
            "files": {
                "bin": {"type": "directory"},
                "bin/java": {
                    "type": "file",
                    "executable": true,
                    "downloads": {"raw": {"sha1": "aaaa", "size": 3, "url": "https://example.invalid/java"}}
                },
                "lib/escape": {"type": "file", "downloads": {"raw": {"sha1": "bbbb", "size": 1, "url": "https://example.invalid/x"}}}
            }
        });
        let dir = std::env::temp_dir().join(format!("qelvo-runtime-test-{}", std::process::id()));
        let plan = build_runtime_plan(&runtime, &files, &dir).unwrap();
        assert_eq!(plan.downloads.len(), 2);
        assert!(plan.downloads.iter().any(|d| d.dest.ends_with("bin/java")));
        let bad = serde_json::json!({"files": {"../../etc/passwd": {"type": "file", "downloads": {"raw": {"sha1": "a", "size": 1, "url": "https://x"}}}}});
        assert!(build_runtime_plan(&runtime, &bad, &dir).is_err());
        let bad_link =
            serde_json::json!({"files": {"bin/java": {"type": "link", "target": "../../outside"}}});
        assert!(build_runtime_plan(&runtime, &bad_link, &dir).is_err());
        let sibling_link = serde_json::json!({"files": {
            "legal/java.compiler/ADDITIONAL_LICENSE_INFO": {
                "type": "link",
                "target": "../java.base/ADDITIONAL_LICENSE_INFO"
            }
        }});
        let sibling_plan = build_runtime_plan(&runtime, &sibling_link, &dir).unwrap();
        assert!(sibling_plan.actions.iter().any(|action| matches!(
            action,
            RuntimeFileAction::Link { path, target }
                if *path == dir.join("legal/java.compiler/ADDITIONAL_LICENSE_INFO")
                    && *target == dir.join("legal/java.base/ADDITIONAL_LICENSE_INFO")
        )));
    }

    #[test]
    fn merge_preserves_manual_downloaded_and_disabled_entries() {
        let dir = std::env::temp_dir().join(format!("qelvo-java-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, source: &str, disabled: bool| {
            let path = dir.join(name);
            std::fs::write(&path, b"x").unwrap();
            JavaInstallation {
                path,
                version_string: "17.0.8".into(),
                major_version: 17,
                vendor: "OpenJDK".into(),
                arch: "x86_64".into(),
                source: source.into(),
                disabled,
                is_jdk: false,
            }
        };
        let manual = make("manual-java", "manual_add", false);
        let downloaded = make("managed-java", "mojang", false);
        let missing = dir.join("missing-java");
        let mut disabled = manual.clone();
        disabled.path = missing.clone();
        disabled.disabled = true;
        let stale = dir.join("stale-java");
        let mut stale_item = manual.clone();
        stale_item.path = stale.clone();

        let mut fresh_manual = manual.clone();
        fresh_manual.version_string = "17.0.12".into();
        fresh_manual.source = "PATH".into();
        let fresh_downloaded = downloaded.clone();
        let added = make("path-java", "PATH", false);

        let merged = merge_java_installations(
            vec![
                manual.clone(),
                downloaded.clone(),
                disabled.clone(),
                stale_item,
            ],
            vec![fresh_manual, fresh_downloaded, added.clone()],
        );
        assert!(merged.iter().all(|item| item.path != stale));
        let kept_manual = merged.iter().find(|item| item.path == manual.path).unwrap();
        assert_eq!(kept_manual.source, "manual_add");
        assert_eq!(kept_manual.version_string, "17.0.12");
        assert!(merged.iter().any(|item| item.path == downloaded.path));
        let kept_disabled = merged.iter().find(|item| item.path == missing).unwrap();
        assert!(kept_disabled.disabled);
        assert!(merged.iter().any(|item| item.path == added.path));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn probe_java_runs_fake_script() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("qelvo-java-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("java");
        std::fs::write(&script, "#!/bin/sh\necho 'openjdk version \"17.0.9\" 2024-01-01' >&2\necho 'OpenJDK Runtime Environment' >&2\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let install = probe_java(&script, "test").unwrap();
        assert_eq!(install.major_version, 17);
        assert_eq!(install.version_string, "17.0.9");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
