use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result, bail};

use crate::api::types::JavaInfo;
use crate::core::Core;

/// Result of running `java -version` for one executable. JVM startup takes
/// 50-200 ms, so probing the same runtime on every settings/instance page
/// would add up quickly. Entries are invalidated by file size + mtime.
#[derive(Clone)]
pub(crate) struct CachedJava {
    modified: i64,
    len: u64,
    info: JavaInfo,
}

fn modified_millis(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

pub fn detect(core: &Core) -> Vec<JavaInfo> {
    let mut candidates = BTreeSet::new();
    let settings = core.settings_snapshot();
    if let Some(java) = settings.default_java {
        if !java.trim().is_empty() {
            candidates.insert(PathBuf::from(java));
        }
    }
    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        candidates.insert(PathBuf::from(java_home).join(java_binary()));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let candidate = dir.join(java_binary());
            if candidate.is_file() {
                candidates.insert(candidate);
            }
        }
    }
    for base in common_java_homes() {
        if base.is_dir() {
            collect_java(&base, 3, &mut candidates);
        }
    }
    let runtime = core.game_root().join("runtime");
    if runtime.is_dir() {
        collect_java(&runtime, 5, &mut candidates);
    }

    let paths: Vec<PathBuf> = candidates
        .into_iter()
        .filter(|path| path.is_file())
        .collect();
    let inspected = parallel_inspect(core, &paths);

    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for info in inspected.into_iter().flatten() {
        let key = format!("{}:{}", info.version, info.path);
        if seen.insert(key) {
            result.push(info);
        }
    }
    result.sort_by(|a, b| b.major.cmp(&a.major));
    result
}

fn parallel_inspect(core: &Core, paths: &[PathBuf]) -> Vec<Option<JavaInfo>> {
    if paths.is_empty() {
        return Vec::new();
    }
    let workers = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(2)
        .min(4)
        .min(paths.len());
    if workers <= 1 || paths.len() < 2 {
        return paths
            .iter()
            .map(|path| inspect_path(core, path).ok())
            .collect();
    }
    let next = AtomicUsize::new(0);
    let output = Mutex::new((0..paths.len()).map(|_| None).collect::<Vec<_>>());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                if index >= paths.len() {
                    break;
                }
                let info = inspect_path(core, &paths[index]).ok();
                if let Ok(mut values) = output.lock() {
                    values[index] = info;
                }
            });
        }
    });
    output.into_inner().unwrap_or_else(|poison| poison.into_inner())
}

pub fn inspect(core: &Core, path: &str) -> Result<JavaInfo> {
    let path = PathBuf::from(path);
    if !path.is_file() {
        bail!("Java executable not found: {}", path.display());
    }
    inspect_path(core, &path)
}

fn inspect_path(core: &Core, path: &Path) -> Result<JavaInfo> {
    let metadata = std::fs::metadata(path).ok();
    let modified = metadata.as_ref().map(modified_millis).unwrap_or(0);
    let len = metadata.as_ref().map(|value| value.len()).unwrap_or(0);
    if let Some(cached) = core.java_cache.lock().get(path) {
        if cached.modified == modified && cached.len == len {
            return Ok(cached.info.clone());
        }
    }

    let info = probe(path)?;
    core.java_cache.lock().insert(
        path.to_path_buf(),
        CachedJava {
            modified,
            len,
            info: info.clone(),
        },
    );
    Ok(info)
}

fn probe(path: &Path) -> Result<JavaInfo> {
    let output = Command::new(path)
        .arg("-XshowSettings:properties")
        .arg("-version")
        .output()
        .with_context(|| format!("failed to run {}", path.display()))?;
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let mut version = String::new();
    let mut vendor = String::new();
    let mut arch = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("java.version =") {
            version = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("java.vendor =") {
            vendor = value.trim().to_owned();
        } else if let Some(value) = line.strip_prefix("os.arch =") {
            arch = value.trim().to_owned();
        }
    }
    if version.is_empty() {
        for token in text.split_whitespace() {
            let token = token.trim_matches('"');
            if token.starts_with("1.") || token.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                if token.contains('.') || token.contains('_') {
                    version = token.to_owned();
                    break;
                }
            }
        }
    }
    let major = parse_major(&version).unwrap_or(0);
    Ok(JavaInfo {
        path: path.to_string_lossy().to_string(),
        version,
        vendor,
        arch,
        major,
    })
}

fn parse_major(version: &str) -> Option<u32> {
    if let Some(rest) = version.strip_prefix("1.") {
        let major = rest
            .split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or_default();
        return major.parse().ok();
    }
    version
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap_or_default()
        .parse()
        .ok()
}

fn java_binary() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

fn common_java_homes() -> Vec<PathBuf> {
    if cfg!(windows) {
        vec![
            PathBuf::from(r"C:\Program Files\Java"),
            PathBuf::from(r"C:\Program Files\Eclipse Adoptium"),
            PathBuf::from(r"C:\Program Files\Microsoft"),
            PathBuf::from(r"C:\Program Files\Zulu"),
        ]
    } else if cfg!(target_os = "macos") {
        vec![
            PathBuf::from("/Library/Java/JavaVirtualMachines"),
            PathBuf::from("/System/Library/Java/JavaVirtualMachines"),
        ]
    } else {
        vec![
            PathBuf::from("/usr/lib/jvm"),
            PathBuf::from("/usr/java"),
            PathBuf::from("/opt/java"),
        ]
    }
}

fn collect_java(dir: &Path, depth: usize, output: &mut BTreeSet<PathBuf>) {
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_java(&path, depth - 1, output);
        } else if path.file_name().and_then(|name| name.to_str()) == Some(java_binary()) {
            output.insert(path);
        }
    }
}
