//! Minecraft launch argument generation, natives extraction and launch plans.
//!
//! The game process is always started from an argument list, never through a
//! shell. User-configured pre/post commands are explicitly documented as
//! shell commands in settings; the JVM/game process itself never goes through
//! one.

use crate::logs::redact_args;
use crate::manifest::{
    ArgumentEntry, Artifact, Library, VersionDownloads, VersionJson, VersionSummary,
};
use crate::paths::safe_relative_path;
use crate::rules::{RuleContext, evaluate_rules};
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug, Default)]
pub struct LaunchAccount {
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
    pub xuid: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuickPlay {
    Singleplayer(String),
    Multiplayer(String),
    Realms(String),
}

#[derive(Clone, Debug)]
pub struct LaunchConfig {
    pub version_id: String,
    pub version_type: String,
    pub game_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub libraries_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub client_jar: PathBuf,
    pub logging_file: Option<PathBuf>,
    pub java_executable: PathBuf,
    pub memory_mb: Option<u32>,
    pub min_memory_mb: Option<u32>,
    pub extra_jvm_args: Vec<String>,
    pub extra_game_args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub window: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub demo: bool,
    pub quick_play: Option<QuickPlay>,
    pub account: LaunchAccount,
    pub launcher_name: String,
    pub launcher_version: String,
}

impl Default for LaunchConfig {
    fn default() -> Self {
        Self {
            version_id: String::new(),
            version_type: "release".into(),
            game_dir: PathBuf::from("."),
            assets_dir: PathBuf::from("assets"),
            libraries_dir: PathBuf::from("libraries"),
            natives_dir: PathBuf::from("natives"),
            client_jar: PathBuf::from("client.jar"),
            logging_file: None,
            java_executable: PathBuf::from("java"),
            memory_mb: Some(2048),
            min_memory_mb: None,
            extra_jvm_args: Vec::new(),
            extra_game_args: Vec::new(),
            env: BTreeMap::new(),
            window: None,
            fullscreen: false,
            demo: false,
            quick_play: None,
            account: LaunchAccount::default(),
            launcher_name: "Qelvo".into(),
            launcher_version: env!("CARGO_PKG_VERSION").into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct NativeJar {
    pub path: PathBuf,
    pub excludes: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub secrets: Vec<String>,
    pub main_class: String,
    pub classpath: Vec<PathBuf>,
}

impl LaunchPlan {
    /// Arguments safe for logging, UI display and crash reports.
    pub fn masked_args(&self) -> Vec<String> {
        redact_args(&self.args, &self.secrets)
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        for (key, value) in &self.env {
            command.env(key, value);
        }
        command
    }

    /// Human-readable command line with sensitive values masked.
    pub fn command_line(&self) -> String {
        let mut parts = vec![shell_quote(&self.program.to_string_lossy())];
        parts.extend(self.masked_args().iter().map(|a| shell_quote(a)));
        parts.join(" ")
    }

    pub fn script(&self, windows_batch: bool) -> String {
        if windows_batch {
            let mut lines = vec!["@echo off".to_string(), "setlocal".to_string()];
            for (key, value) in &self.env {
                lines.push(format!("set \"{key}={}\"", value.replace('"', "\"\"")));
            }
            let mut command = batch_quote(&self.program.to_string_lossy()).to_string();
            for arg in self.masked_args() {
                command.push(' ');
                command.push_str(&batch_quote(&arg));
            }
            lines.push(command);
            lines.join("\r\n")
        } else {
            let mut lines = vec!["#!/bin/sh".to_string(), "set -e".to_string()];
            for (key, value) in &self.env {
                lines.push(format!("export {key}={}", shell_quote(value)));
            }
            let mut command = shell_quote(&self.program.to_string_lossy());
            for arg in self.masked_args() {
                command.push(' ');
                command.push_str(&shell_quote(&arg));
            }
            lines.push(command);
            lines.join("\n")
        }
    }
}

fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./:=+,@%".contains(c))
    {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

fn batch_quote(value: &str) -> String {
    if !value.is_empty() && !value.chars().any(|c| " \t\"&|<>^%".contains(c)) {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('"', "\"\""))
    }
}

/// Resolve the full inherited version JSON by loading `inheritsFrom` parents.
/// Loader profiles (Fabric, Quilt, Forge) inherit the vanilla version JSON.
pub fn load_merged_version(versions_dir: &Path, id: &str) -> Result<VersionJson> {
    let mut seen = HashSet::new();
    let mut chain = Vec::new();
    let mut current = id.to_string();
    loop {
        if !seen.insert(current.clone()) {
            bail!(
                "{}",
                t!("core.launch.version_inheritance_cycle", current = (current))
            );
        }
        let path = versions_dir.join(&current).join(format!("{current}.json"));
        let bytes = std::fs::read(&path).with_context(|| {
            t!(
                "core.launch.could_not_read_version_file",
                arg0 = (path.display())
            )
        })?;
        let version: VersionJson = VersionJson::parse(&bytes)?;
        let parent = version.inherits_from.clone();
        chain.push(version);
        match parent {
            Some(parent) if !parent.is_empty() && parent != current => current = parent,
            _ => break,
        }
    }
    chain.reverse();
    let mut merged = chain.remove(0);
    for child in chain {
        merged = merge_version_json(&merged, &child);
    }
    Ok(merged)
}

/// Merge an inheriting (loader) version JSON onto its parent (vanilla).
pub fn merge_version_json(parent: &VersionJson, child: &VersionJson) -> VersionJson {
    let mut out = child.clone();
    if out.main_class.is_empty() {
        out.main_class = parent.main_class.clone();
    }
    if out.assets.is_none() {
        out.assets = parent.assets.clone();
    }
    if out.asset_index.is_none() {
        out.asset_index = parent.asset_index.clone();
    }
    if out.downloads.is_none() {
        out.downloads = parent.downloads.clone();
    } else if let (Some(child_dl), Some(parent_dl)) = (&mut out.downloads, &parent.downloads) {
        if child_dl.client.is_none() {
            child_dl.client = parent_dl.client.clone();
        }
        if child_dl.server.is_none() {
            child_dl.server = parent_dl.server.clone();
        }
    }
    if out.java_version.is_none() {
        out.java_version = parent.java_version.clone();
    }
    if out.logging.is_none() {
        out.logging = parent.logging.clone();
    }
    if out.version_type.is_empty() || out.version_type == "release" {
        out.version_type = parent.version_type.clone();
    }
    if out.release_time.is_none() {
        out.release_time = parent.release_time.clone();
    }
    if out.time.is_none() {
        out.time = parent.time.clone();
    }
    if out.minecraft_arguments.is_none() {
        out.minecraft_arguments = parent.minecraft_arguments.clone();
    }
    out.id = if out.id.is_empty() {
        parent.id.clone()
    } else {
        out.id.clone()
    };

    // Child libraries take precedence over parent libraries with the same
    // Maven coordinate; parent libraries follow in classpath order.
    let mut libraries = Vec::new();
    let mut seen = HashSet::new();
    for lib in child.libraries.iter().chain(parent.libraries.iter()) {
        if seen.insert(lib.name.clone()) {
            libraries.push(lib.clone());
        }
    }
    out.libraries = libraries;

    // Parent arguments come first, then child additions.
    match (&parent.arguments, &child.arguments) {
        (Some(p), Some(c)) => {
            let mut args = p.clone();
            args.game.extend(c.game.clone());
            args.jvm.extend(c.jvm.clone());
            args.default_user_jvm.extend(c.default_user_jvm.clone());
            out.arguments = Some(args);
        }
        (Some(p), None) => out.arguments = Some(p.clone()),
        (None, Some(c)) => out.arguments = Some(c.clone()),
        (None, None) => {}
    }
    out
}

/// Effective artifact for a library, including legacy manifests that only
/// specify `url`, `sha1` and `size` outside `downloads`.
pub fn library_artifact(library: &Library) -> Option<Artifact> {
    if let Some(artifact) = library
        .downloads
        .as_ref()
        .and_then(|downloads| downloads.artifact.as_ref())
    {
        let mut artifact = artifact.clone();
        if artifact.path.is_empty() {
            artifact.path = library.maven_path()?;
        }
        if artifact.url.is_empty() {
            let base = library
                .url
                .clone()
                .unwrap_or_else(|| "https://libraries.minecraft.net/".to_string());
            artifact.url = format!("{}{}", ensure_slash(&base), artifact.path);
        }
        return Some(artifact);
    }
    // Legacy library with no artifact block: derive from Maven coordinates.
    let path = library.maven_path()?;
    let base = library
        .url
        .clone()
        .unwrap_or_else(|| "https://libraries.minecraft.net/".to_string());
    Some(Artifact {
        path: path.clone(),
        sha1: library.sha1.clone().unwrap_or_default(),
        size: library.size.unwrap_or(0),
        url: format!("{}{}", ensure_slash(&base), path),
    })
}

fn ensure_slash(base: &str) -> String {
    if base.ends_with('/') {
        base.to_string()
    } else {
        format!("{base}/")
    }
}

/// All library artifacts that apply on the given platform (allowed by rules).
pub fn applicable_libraries(version: &VersionJson, ctx: &RuleContext) -> Vec<Library> {
    version
        .libraries
        .iter()
        .filter(|lib| evaluate_rules(&lib.rules, ctx))
        .cloned()
        .collect()
}

/// Native jars to extract for legacy versions, filtered by rules and OS.
pub fn native_jars(
    version: &VersionJson,
    ctx: &RuleContext,
    libraries_dir: &Path,
) -> Vec<NativeJar> {
    let bits = if ctx.arch.eq_ignore_ascii_case("x86") || ctx.arch.eq_ignore_ascii_case("i386") {
        "32"
    } else {
        "64"
    };
    let mut jars = Vec::new();
    for lib in applicable_libraries(version, ctx) {
        let Some(natives) = &lib.natives else {
            continue;
        };
        let Some(template) = natives.get(&ctx.os_name).or_else(|| {
            (ctx.os_name == "osx")
                .then(|| natives.get("macos"))
                .flatten()
        }) else {
            continue;
        };
        let classifier = template.replace("${arch}", bits);
        let Some(downloads) = &lib.downloads else {
            continue;
        };
        let Some(classifiers) = &downloads.classifiers else {
            continue;
        };
        let Some(artifact) = classifiers.get(&classifier) else {
            continue;
        };
        let rel = if artifact.path.is_empty() {
            format!("{}-{}.jar", lib.name.replace(':', "-"), classifier)
        } else {
            artifact.path.clone()
        };
        let excludes = lib
            .extract
            .as_ref()
            .map(|extract| extract.exclude.clone())
            .unwrap_or_default();
        jars.push(NativeJar {
            path: libraries_dir.join(rel),
            excludes,
        });
    }
    jars
}

/// Extract native jars into `natives_dir`, enforcing safe paths and rejecting
/// symlinks and excluded entries.
pub fn extract_natives(jars: &[NativeJar], natives_dir: &Path) -> Result<usize> {
    std::fs::create_dir_all(natives_dir)?;
    let mut extracted = 0usize;
    for jar in jars {
        let file = std::fs::File::open(&jar.path).with_context(|| {
            t!(
                "core.launch.could_not_open_native_library",
                arg0 = (jar.path.display())
            )
        })?;
        let mut archive = zip::ZipArchive::new(file).with_context(|| {
            t!(
                "core.launch.could_not_read_native_library",
                arg0 = (jar.path.display())
            )
        })?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().map(|n| n.into_owned()).map_err(|e| {
                anyhow::anyhow!(
                    "{}",
                    t!("core.launch.invalid_native_library_entry_name", e = (e))
                )
            })?;
            if entry
                .unix_mode()
                .is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                bail!(
                    "{}",
                    t!(
                        "core.launch.native_library_contains_a_symbolic_link",
                        name = (name)
                    )
                );
            }
            if name.starts_with("META-INF/") {
                continue;
            }
            let excluded = jar
                .excludes
                .iter()
                .any(|prefix| name.starts_with(prefix.trim_end_matches('/')));
            if excluded {
                continue;
            }
            let rel = safe_relative_path(&name)?;
            // Native libraries are extracted into a flat/relative layout; keep
            // only the entry's relative path inside the natives directory.
            let dest = native_destination(natives_dir, &rel)?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            std::fs::write(&dest, bytes)?;
            extracted += 1;
        }
    }
    Ok(extracted)
}

fn native_destination(natives_dir: &Path, rel: &Path) -> Result<PathBuf> {
    if !natives_dir.exists() {
        std::fs::create_dir_all(natives_dir)?;
    }
    crate::paths::safe_join(natives_dir, &rel.to_string_lossy())
}

fn expand_entries(entries: &[ArgumentEntry], ctx: &RuleContext, out: &mut Vec<String>) {
    for entry in entries {
        match entry {
            ArgumentEntry::Plain(value) => out.push(value.clone()),
            ArgumentEntry::Conditional { rules, value } => {
                if evaluate_rules(rules, ctx) {
                    value.push_into(out);
                }
            }
        }
    }
}

/// Build the complete launch plan (JVM arguments + main class + game arguments).
pub fn build_launch_plan(
    version: &VersionJson,
    cfg: &LaunchConfig,
    base_ctx: &RuleContext,
) -> Result<LaunchPlan> {
    if version.main_class.is_empty() {
        bail!("{}", t!("core.launch.version_json_is_missing_mainclass"));
    }
    let mut ctx = base_ctx.clone();
    ctx.features.insert("is_demo_user".into(), cfg.demo);
    ctx.features
        .insert("has_custom_resolution".into(), cfg.window.is_some());
    // Quick play arguments are appended explicitly below; do not enable the
    // manifest's has_quick_plays_support feature, which would also emit
    // --quickPlayPath with an unset launcher path.
    ctx.features.insert("has_quick_plays_support".into(), false);
    ctx.features
        .insert("is_quick_play_singleplayer".into(), false);
    ctx.features
        .insert("is_quick_play_multiplayer".into(), false);
    ctx.features.insert("is_quick_play_realms".into(), false);

    let libraries = applicable_libraries(version, &ctx);
    let mut classpath: Vec<PathBuf> = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();
    for lib in &libraries {
        if let Some(artifact) = library_artifact(lib) {
            if artifact.path.is_empty() {
                continue;
            }
            // Library paths are untrusted manifest data.
            let safe_rel = safe_relative_path(&artifact.path)
                .with_context(|| t!("core.launch.illegal_path_for_library", arg0 = (lib.name)))?;
            let path = cfg.libraries_dir.join(safe_rel);
            if seen_paths.insert(path.clone()) {
                classpath.push(path);
            }
        }
    }
    if !cfg.client_jar.as_os_str().is_empty() {
        classpath.push(cfg.client_jar.clone());
    }
    let separator = if ctx.os_name == "windows" { ";" } else { ":" };
    let classpath_joined = classpath
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(separator);

    let asset_index_name = version
        .asset_index
        .as_ref()
        .map(|a| a.id.clone())
        .or_else(|| version.assets.clone())
        .unwrap_or_else(|| "legacy".to_string());

    let mut substitutions: HashMap<&'static str, String> = HashMap::new();
    substitutions.insert("auth_player_name", cfg.account.username.clone());
    substitutions.insert("version_name", cfg.version_id.clone());
    substitutions.insert(
        "game_directory",
        cfg.game_dir.to_string_lossy().into_owned(),
    );
    substitutions.insert("assets_root", cfg.assets_dir.to_string_lossy().into_owned());
    substitutions.insert("game_assets", cfg.assets_dir.to_string_lossy().into_owned());
    substitutions.insert("assets_index_name", asset_index_name);
    substitutions.insert("auth_uuid", cfg.account.uuid.replace('-', ""));
    substitutions.insert("auth_access_token", cfg.account.access_token.clone());
    substitutions.insert(
        "auth_session",
        if cfg.account.access_token.is_empty() {
            "-".into()
        } else {
            cfg.account.access_token.clone()
        },
    );
    substitutions.insert("clientid", "0".to_string());
    substitutions.insert(
        "auth_xuid",
        cfg.account.xuid.clone().unwrap_or_else(|| "0".into()),
    );
    substitutions.insert(
        "user_type",
        if cfg.account.user_type.is_empty() {
            "legacy".into()
        } else {
            cfg.account.user_type.clone()
        },
    );
    substitutions.insert(
        "version_type",
        if cfg.version_type.is_empty() {
            version.version_type.clone()
        } else {
            cfg.version_type.clone()
        },
    );
    substitutions.insert("user_properties", "{}".into());
    substitutions.insert(
        "resolution_width",
        cfg.window.map(|(w, _)| w.to_string()).unwrap_or_default(),
    );
    substitutions.insert(
        "resolution_height",
        cfg.window.map(|(_, h)| h.to_string()).unwrap_or_default(),
    );
    substitutions.insert(
        "library_directory",
        cfg.libraries_dir.to_string_lossy().into_owned(),
    );
    substitutions.insert("classpath_separator", separator.to_string());
    substitutions.insert("launcher_name", cfg.launcher_name.clone());
    substitutions.insert("launcher_version", cfg.launcher_version.clone());
    substitutions.insert("classpath", classpath_joined.clone());
    substitutions.insert(
        "natives_directory",
        cfg.natives_dir.to_string_lossy().into_owned(),
    );
    substitutions.insert("primary_jar", cfg.client_jar.to_string_lossy().into_owned());
    substitutions.insert("primary_jar_name", format!("{}.jar", cfg.version_id));

    let substitute = |input: &str| -> String {
        let mut output = input.to_string();
        for (key, value) in &substitutions {
            let pattern = format!("${{{key}}}");
            if output.contains(&pattern) {
                output = output.replace(&pattern, value);
            }
        }
        // Path placeholders from quick play features we don't emit are empty.
        for key in [
            "quickPlayPath",
            "quickPlaySingleplayer",
            "quickPlayMultiplayer",
            "quickPlayRealms",
        ] {
            let pattern = format!("${{{key}}}");
            if output.contains(&pattern) {
                output = output.replace(&pattern, "");
            }
        }
        output
    };

    // --- JVM arguments ---
    let mut jvm_args: Vec<String> = Vec::new();
    let mut has_classpath = false;
    let mut has_library_path = false;
    if let Some(args) = &version.arguments {
        expand_entries(&args.jvm, &ctx, &mut jvm_args);
        has_classpath = jvm_args.iter().any(|a| a.contains("${classpath}"));
        has_library_path = jvm_args.iter().any(|a| a.contains("-Djava.library.path"));
    }
    if !has_library_path {
        jvm_args.push(format!(
            "-Djava.library.path={}",
            cfg.natives_dir.to_string_lossy()
        ));
    }
    if let Some(logging) = &version.logging
        && let Some(path) = &cfg.logging_file
    {
        let arg = logging
            .client
            .argument
            .replace("${path}", &path.to_string_lossy());
        if !arg.is_empty() {
            jvm_args.push(arg);
        }
    }
    if let Some(min) = cfg.min_memory_mb
        && min > 0
    {
        jvm_args.push(format!("-Xms{min}M"));
    }
    if let Some(memory) = cfg.memory_mb
        && memory > 0
    {
        jvm_args.push(format!("-Xmx{memory}M"));
    }
    for arg in &cfg.extra_jvm_args {
        if !arg.trim().is_empty() {
            jvm_args.push(arg.clone());
        }
    }
    if !has_classpath {
        jvm_args.push("-cp".into());
        jvm_args.push(classpath_joined.clone());
    }
    let jvm_args: Vec<String> = jvm_args.iter().map(|a| substitute(a)).collect();

    // --- Game arguments ---
    let mut game_args: Vec<String> = Vec::new();
    if let Some(args) = &version.arguments {
        expand_entries(&args.game, &ctx, &mut game_args);
    } else if let Some(legacy) = &version.minecraft_arguments {
        game_args.extend(legacy.split_whitespace().map(|s| s.to_string()));
    } else {
        bail!(
            "{}",
            t!("core.launch.version_json_has_neither_arguments_nor")
        );
    }
    if cfg.fullscreen && !game_args.iter().any(|a| a == "--fullscreen") {
        game_args.push("--fullscreen".into());
    }
    if let Some(quick_play) = &cfg.quick_play {
        let (flag, value) = match quick_play {
            QuickPlay::Singleplayer(world) => ("--quickPlaySingleplayer", world),
            QuickPlay::Multiplayer(addr) => ("--quickPlayMultiplayer", addr),
            QuickPlay::Realms(id) => ("--quickPlayRealms", id),
        };
        if !game_args.iter().any(|a| a == flag) {
            game_args.push(flag.into());
            game_args.push(value.clone());
        }
    }
    for arg in &cfg.extra_game_args {
        if !arg.trim().is_empty() {
            game_args.push(arg.clone());
        }
    }
    let mut game_args: Vec<String> = game_args.iter().map(|a| substitute(a)).collect();

    // Avoid a duplicate --demo if the manifest already added it.
    if cfg.demo && game_args.iter().filter(|a| a.as_str() == "--demo").count() > 1 {
        let mut seen = false;
        game_args.retain(|arg| {
            if arg == "--demo" {
                if seen {
                    return false;
                }
                seen = true;
            }
            true
        });
    }

    let mut args = jvm_args;
    args.push(version.main_class.clone());
    args.append(&mut game_args);

    let mut secrets = Vec::new();
    if cfg.account.access_token.len() >= 4 {
        secrets.push(cfg.account.access_token.clone());
    }
    Ok(LaunchPlan {
        program: cfg.java_executable.clone(),
        args,
        env: cfg.env.clone(),
        secrets,
        main_class: version.main_class.clone(),
        classpath,
    })
}

/// Construct a `VersionJson` style download summary for a manifest entry.
pub fn version_summary_client_download(
    version: &VersionJson,
) -> Option<&crate::manifest::DownloadInfo> {
    version.downloads.as_ref().and_then(|d| d.client.as_ref())
}

/// Helper used by tests and installer code: build bare downloads for a version.
pub fn client_download(version: &VersionJson) -> Option<&VersionDownloads> {
    version.downloads.as_ref()
}

/// Ensure a version JSON has a `downloads.client` entry available.
pub fn require_client_download(version: &VersionJson) -> Result<&crate::manifest::DownloadInfo> {
    version
        .downloads
        .as_ref()
        .and_then(|d| d.client.as_ref())
        .context(t!("core.launch.version_json_is_missing_client_download"))
}

/// Sort and normalize version summaries list from raw manifest (utility for UI).
pub fn sorted_versions(mut versions: Vec<VersionSummary>) -> Vec<VersionSummary> {
    versions.sort_by(|a, b| b.release_time.cmp(&a.release_time));
    versions
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::VersionJson;

    fn linux_ctx() -> RuleContext {
        RuleContext {
            os_name: "linux".into(),
            os_version: "6.0".into(),
            arch: "x86_64".into(),
            features: BTreeMap::new(),
        }
    }

    fn sample_modern() -> VersionJson {
        serde_json::from_value(serde_json::json!({
            "id": "1.21",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "assets": "17",
            "assetIndex": {"id":"17","sha1":"aaaa","size":1,"url":"https://example.invalid/17.json"},
            "downloads": {"client":{"sha1":"cccc","size":10,"url":"https://example.invalid/client.jar"}},
            "javaVersion": {"component":"java-runtime-gamma","majorVersion":17},
            "libraries": [
                {"name":"com.example:lib:1.0","downloads":{"artifact":{"path":"com/example/lib/1.0/lib-1.0.jar","sha1":"bbbb","size":2,"url":"https://example.invalid/lib.jar"}}},
                {"name":"com.example:winonly:1.0","downloads":{"artifact":{"path":"com/example/winonly/1.0/winonly-1.0.jar","sha1":"dddd","size":2,"url":"https://example.invalid/win.jar"}},"rules":[{"action":"allow","os":{"name":"windows"}}]},
                {"name":"com.example:macjvm:1.0","downloads":{"artifact":{"path":"com/example/macjvm/1.0/macjvm-1.0.jar","sha1":"eeee","size":2,"url":"https://example.invalid/mac.jar"}},"rules":[{"action":"allow","os":{"name":"osx"}}]}
            ],
            "arguments": {
                "jvm": [
                    {"rules":[{"action":"allow","os":{"name":"osx"}}],"value":["-XstartOnFirstThread"]},
                    "-Djava.library.path=${natives_directory}",
                    "-cp",
                    "${classpath}"
                ],
                "game": [
                    "--username", "${auth_player_name}",
                    "--version", "${version_name}",
                    "--gameDir", "${game_directory}",
                    "--assetsDir", "${assets_root}",
                    "--assetIndex", "${assets_index_name}",
                    "--uuid", "${auth_uuid}",
                    "--accessToken", "${auth_access_token}",
                    {"rules":[{"action":"allow","features":{"has_custom_resolution":true}}],"value":["--width","${resolution_width}","--height","${resolution_height}"]},
                    {"rules":[{"action":"allow","features":{"is_demo_user":true}}],"value":"--demo"}
                ]
            }
        }))
        .unwrap()
    }

    fn sample_legacy() -> VersionJson {
        serde_json::from_value(serde_json::json!({
            "id": "1.7.10",
            "type": "release",
            "mainClass": "net.minecraft.client.main.Main",
            "downloads": {"client":{"sha1":"cccc","size":10,"url":"https://example.invalid/client.jar"}},
            "libraries": [
                {"name":"com.example:lib:1.0","downloads":{"artifact":{"path":"com/example/lib/1.0/lib-1.0.jar","sha1":"bbbb","size":2,"url":"https://example.invalid/lib.jar"}}}
            ],
            "minecraftArguments": "--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory} --assetsDir ${assets_root} --assetIndex ${assets_index_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} --userProperties ${user_properties} --userType ${user_type}"
        }))
        .unwrap()
    }

    fn cfg() -> LaunchConfig {
        LaunchConfig {
            version_id: "1.21".into(),
            game_dir: PathBuf::from("/games/mc"),
            assets_dir: PathBuf::from("/games/mc/assets"),
            libraries_dir: PathBuf::from("/games/mc/libraries"),
            natives_dir: PathBuf::from("/games/mc/versions/1.21/natives"),
            client_jar: PathBuf::from("/games/mc/versions/1.21/1.21.jar"),
            account: LaunchAccount {
                username: "Steve".into(),
                uuid: "123e4567-e89b-12d3-a456-426614174000".into(),
                access_token: "secret-access-token-1234".into(),
                user_type: "msa".into(),
                xuid: Some("12345".into()),
            },
            ..Default::default()
        }
    }

    #[test]
    fn modern_launch_plan_filters_libraries_and_rules() {
        let plan = build_launch_plan(&sample_modern(), &cfg(), &linux_ctx()).unwrap();
        assert_eq!(plan.program, PathBuf::from("java"));
        assert_eq!(plan.main_class, "net.minecraft.client.main.Main");
        let expected_lib = cfg()
            .libraries_dir
            .join(safe_relative_path("com/example/lib/1.0/lib-1.0.jar").unwrap());
        let expected_client = cfg().client_jar;
        assert!(plan.classpath.contains(&expected_lib));
        assert!(plan.classpath.contains(&expected_client));
        let cp_index = plan.args.iter().position(|a| a == "-cp").unwrap();
        let cp = &plan.args[cp_index + 1];
        assert!(cp.contains(&expected_lib.to_string_lossy().to_string()));
        assert!(cp.contains(&expected_client.to_string_lossy().to_string()));
        assert!(!cp.contains("winonly"));
        assert!(!cp.contains("macjvm"));
        assert!(!plan.args.iter().any(|a| a == "-XstartOnFirstThread"));
        assert!(plan.args.contains(&"--username".to_string()));
        assert!(plan.args.contains(&"Steve".to_string()));
        assert!(plan.args.contains(&"secret-access-token-1234".to_string()));
        assert!(plan.args.contains(&"/games/mc/assets".to_string()));
        assert!(plan.args.contains(&"17".to_string()));
        assert!(!plan.args.iter().any(|a| a == "--demo"));
        assert!(!plan.args.iter().any(|a| a == "--width"));
        assert!(plan.args.iter().any(|a| a == "-Xmx2048M"));
        assert!(
            plan.args
                .iter()
                .any(|a| a.starts_with("-Djava.library.path="))
        );
        assert!(!plan.args.iter().any(|a| a.contains("${")));
        // Logging/masked args never expose the access token.
        assert!(
            !plan
                .masked_args()
                .iter()
                .any(|a| a.contains("secret-access-token-1234"))
        );
        assert!(!plan.command_line().contains("secret-access-token-1234"));
    }

    #[test]
    fn modern_plan_adds_resolution_and_demo_args_when_enabled() {
        let mut options = cfg();
        options.window = Some((1280, 720));
        options.demo = true;
        options.fullscreen = true;
        options.memory_mb = None;
        options.min_memory_mb = Some(512);
        options.extra_jvm_args = vec!["-XX:+UseG1GC".into()];
        options.extra_game_args = vec!["--foo".into()];
        let plan = build_launch_plan(&sample_modern(), &options, &linux_ctx()).unwrap();
        let width = plan.args.iter().position(|a| a == "--width").unwrap();
        assert_eq!(plan.args[width + 1], "1280");
        assert_eq!(plan.args[width + 3], "720");
        assert_eq!(plan.args.iter().filter(|a| *a == "--demo").count(), 1);
        assert!(plan.args.contains(&"--fullscreen".to_string()));
        assert!(plan.args.contains(&"--foo".to_string()));
        assert!(plan.args.contains(&"-XX:+UseG1GC".to_string()));
        assert!(plan.args.contains(&"-Xms512M".to_string()));
        assert!(!plan.args.iter().any(|a| a.starts_with("-Xmx")));
    }

    #[test]
    fn legacy_minecraft_arguments_are_used_and_substituted() {
        let mut options = cfg();
        options.version_id = "1.7.10".into();
        options.client_jar = PathBuf::from("/games/mc/versions/1.7.10/1.7.10.jar");
        let plan = build_launch_plan(&sample_legacy(), &options, &linux_ctx()).unwrap();
        assert!(plan.args.contains(&"-cp".to_string()));
        assert!(plan.args.contains(&"--userProperties".to_string()));
        assert!(plan.args.contains(&"{}".to_string()));
        assert!(plan.args.contains(&"--userType".to_string()));
        assert!(plan.args.contains(&"msa".to_string()));
        assert!(plan.args.iter().any(|a| a.is_empty() || !a.contains("${")));
        let game_dir_index = plan.args.iter().position(|a| a == "--gameDir").unwrap();
        assert_eq!(plan.args[game_dir_index + 1], "/games/mc");
    }

    #[test]
    fn substitution_contains_no_placeholders_even_for_custom_values() {
        let mut options = cfg();
        options.account.username = "玩家_测试".into();
        let plan = build_launch_plan(&sample_modern(), &options, &linux_ctx()).unwrap();
        assert!(plan.args.contains(&"玩家_测试".to_string()));
        assert!(!plan.args.iter().any(|a| a.contains("${")));
    }

    #[test]
    fn merge_inherited_loader_profile_with_parent() {
        let parent = sample_modern();
        let child: VersionJson = serde_json::from_value(serde_json::json!({
            "id": "fabric-loader-0.16-1.21",
            "inheritsFrom": "1.21",
            "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "arguments": {"game": [], "jvm": ["-DFabricMcEmu=net.minecraft.client.main.Main"]},
            "libraries": [{"name":"net.fabricmc:fabric-loader:0.16","downloads":{"artifact":{"path":"net/fabricmc/fabric-loader/0.16/fabric-loader-0.16.jar","sha1":"ffff","size":2,"url":"https://example.invalid/fabric.jar"}}}]
        }))
        .unwrap();
        let merged = merge_version_json(&parent, &child);
        assert_eq!(merged.id, "fabric-loader-0.16-1.21");
        assert_eq!(
            merged.main_class,
            "net.fabricmc.loader.impl.launch.knot.KnotClient"
        );
        assert!(merged.downloads.as_ref().unwrap().client.is_some());
        assert!(
            merged
                .libraries
                .iter()
                .any(|l| l.name.contains("fabric-loader"))
        );
        assert!(merged.libraries.iter().any(|l| l.name.contains("lib:1.0")));
        let plan = build_launch_plan(&merged, &cfg(), &linux_ctx()).unwrap();
        assert!(
            plan.args
                .contains(&"-DFabricMcEmu=net.minecraft.client.main.Main".to_string())
        );
        assert!(
            plan.args
                .iter()
                .any(|a| a.contains("fabric-loader-0.16.jar"))
        );
        assert!(
            plan.args
                .iter()
                .any(|a| a == "net.fabricmc.loader.impl.launch.knot.KnotClient")
        );
    }

    #[test]
    fn quick_play_appends_the_right_flag() {
        let mut options = cfg();
        options.quick_play = Some(QuickPlay::Multiplayer("mc.example.com".into()));
        let plan = build_launch_plan(&sample_modern(), &options, &linux_ctx()).unwrap();
        let index = plan
            .args
            .iter()
            .position(|a| a == "--quickPlayMultiplayer")
            .unwrap();
        assert_eq!(plan.args[index + 1], "mc.example.com");
        options.quick_play = Some(QuickPlay::Singleplayer("My World".into()));
        let plan = build_launch_plan(&sample_modern(), &options, &linux_ctx()).unwrap();
        assert!(plan.args.contains(&"--quickPlaySingleplayer".to_string()));
        assert!(plan.args.contains(&"My World".to_string()));
    }

    #[test]
    fn script_quotes_and_masks_tokens() {
        let mut options = cfg();
        options.game_dir = PathBuf::from("/games/my world");
        let plan = build_launch_plan(&sample_modern(), &options, &linux_ctx()).unwrap();
        let script = plan.script(false);
        assert!(script.starts_with("#!/bin/sh"));
        assert!(script.contains("'/games/my world'"));
        assert!(!script.contains("secret-access-token-1234"));
        let bat = plan.script(true);
        assert!(bat.starts_with("@echo off"));
        assert!(!bat.contains("secret-access-token-1234"));
    }

    #[cfg(unix)]
    #[test]
    fn natives_extraction_rejects_unsafe_entries() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("qelvo-native-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let jar_path = dir.join("natives.jar");
        // Build a tiny zip with a safe file, an excluded file and a traversal entry.
        {
            let file = std::fs::File::create(&jar_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file("liblwjgl.so", options).unwrap();
            zip.write_all(b"native").unwrap();
            zip.start_file("META-INF/MANIFEST.MF", options).unwrap();
            zip.write_all(b"meta").unwrap();
            zip.start_file("../evil.txt", options).unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();
        }
        let natives_dir = dir.join("natives");
        let jars = vec![NativeJar {
            path: jar_path,
            excludes: vec!["META-INF".into()],
        }];
        assert!(extract_natives(&jars, &natives_dir).is_err());
        assert!(!dir.join("evil.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
