//! Verified concurrent file downloads with retry, resume and cancellation.
//!
//! Every download is written to a temporary `.part` file in the destination
//! directory, checked for exact size and SHA-1, then atomically renamed.
//! Network and disk work runs on Tokio tasks and never on the UI thread.

use crate::hash::{commit_temp_file, parse_sha1, parse_sha256, sha1_file};
use crate::launch::{applicable_libraries, library_artifact};
use crate::manifest::VersionJson;
use crate::paths::safe_join;
use crate::rules::RuleContext;
use anyhow::{Context, Result, bail};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

pub const DEFAULT_CONCURRENCY: usize = 16;
pub const DEFAULT_RETRIES: u32 = 3;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadItem {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: String,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub label: String,
}

impl DownloadItem {
    pub fn new(url: impl Into<String>, dest: impl Into<PathBuf>, sha1: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            dest: dest.into(),
            sha1: sha1.into(),
            size: None,
            sha256: None,
            label: String::new(),
        }
    }

    pub fn with_size(mut self, size: u64) -> Self {
        self.size = Some(size);
        self
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct DownloadProgress {
    pub total_files: usize,
    pub completed_files: usize,
    pub failed_files: usize,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub speed_bytes_per_sec: u64,
    pub elapsed: Duration,
    pub current: Option<String>,
}

impl DownloadProgress {
    pub fn remaining_files(&self) -> usize {
        self.total_files.saturating_sub(self.completed_files)
    }
    pub fn fraction(&self) -> f32 {
        if self.total_bytes > 0 {
            (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        } else if self.total_files > 0 {
            self.completed_files as f32 / self.total_files as f32
        } else {
            0.0
        }
    }
}

#[derive(Clone)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct DownloadOptions {
    pub concurrency: usize,
    pub retries: u32,
    pub retry_base_delay: Duration,
    pub allow_http: bool,
    /// Progress callbacks are throttled to at most this interval plus completion.
    pub progress_interval: Duration,
    /// Optional user-chosen mirror base URL (default disabled). Hashes are
    /// still verified against the official manifest metadata.
    pub mirror_base_url: Option<String>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            concurrency: DEFAULT_CONCURRENCY,
            retries: DEFAULT_RETRIES,
            retry_base_delay: Duration::from_millis(500),
            allow_http: false,
            progress_interval: Duration::from_millis(100),
            mirror_base_url: None,
        }
    }
}

impl DownloadOptions {
    /// Build download options from launcher settings. Mirror is only used
    /// when the user explicitly selected `DownloadSource::Mirror` and
    /// provided a mirror URL; verification always stays enabled.
    pub fn from_settings(settings: &crate::settings::DownloadSettings) -> Self {
        let mirror_base_url = match settings.source {
            crate::settings::DownloadSource::Mirror => {
                let base = settings.mirror_base_url.trim();
                (!base.is_empty()).then(|| base.to_string())
            }
            crate::settings::DownloadSource::Official => None,
        };
        Self {
            concurrency: settings.concurrency.clamp(1, 64),
            mirror_base_url,
            ..Self::default()
        }
    }
}

/// Rewrite an official Mojang download URL to a user-configured mirror.
/// Non-Mojang URLs (loader installers, Modrinth, CurseForge) are returned
/// unchanged. The mirror itself must be HTTPS (loopback HTTP allowed for
/// local testing); the file hash is still checked against official metadata.
pub fn rewrite_for_mirror(url: &str, mirror_base: &str) -> Result<String> {
    let base = mirror_base.trim().trim_end_matches('/');
    let parsed_base = url::Url::parse(base).context(t!("core.download.invalid_mirror_url"))?;
    match parsed_base.scheme() {
        "https" => {}
        "http" => {
            let host = parsed_base.host_str().unwrap_or("");
            if !matches!(host, "localhost" | "127.0.0.1" | "::1") {
                bail!("{}", t!("core.download.mirror_url_must_use_https_except"));
            }
        }
        _ => bail!("{}", t!("core.download.mirror_url_only_supports_https")),
    }
    let target = url::Url::parse(url).context(t!("core.download.invalid_download_url"))?;
    if target.scheme() != "https" {
        return Ok(url.to_string());
    }
    let host = target.host_str().unwrap_or("").to_ascii_lowercase();
    let path = target.path();
    let mapped = if host == "libraries.minecraft.net" {
        format!("{base}/maven{path}")
    } else if host == "resources.download.minecraft.net" {
        format!("{base}/assets{path}")
    } else if matches!(
        host.as_str(),
        "piston-meta.mojang.com"
            | "piston-data.mojang.com"
            | "launchermeta.mojang.com"
            | "launcher.mojang.com"
    ) {
        format!("{base}{path}")
    } else {
        return Ok(url.to_string());
    };
    Ok(match target.query() {
        Some(query) => format!("{mapped}?{query}"),
        None => mapped,
    })
}

#[derive(Clone, Debug)]
pub struct DownloadSummary {
    pub completed: usize,
    pub skipped: usize,
    pub failed: Vec<(PathBuf, String)>,
    pub cancelled: bool,
    pub bytes_downloaded: u64,
    pub elapsed: Duration,
}

struct SharedProgress {
    total_files: usize,
    completed_files: AtomicUsize,
    failed_files: AtomicUsize,
    total_bytes: u64,
    downloaded_bytes: AtomicU64,
    active_bytes: Mutex<BTreeMap<PathBuf, u64>>,
    start: Instant,
    last_emit: Mutex<Instant>,
    current: Mutex<Option<String>>,
}

impl SharedProgress {
    fn snapshot(&self) -> DownloadProgress {
        let downloaded = self
            .active_bytes
            .lock()
            .map(|map| map.values().sum::<u64>())
            .unwrap_or(0);
        let elapsed = self.start.elapsed().as_secs_f64().max(0.001);
        let stored = self.downloaded_bytes.load(Ordering::Relaxed);
        let total_downloaded = stored.max(downloaded);
        DownloadProgress {
            total_files: self.total_files,
            completed_files: self.completed_files.load(Ordering::Relaxed),
            failed_files: self.failed_files.load(Ordering::Relaxed),
            total_bytes: self.total_bytes,
            downloaded_bytes: total_downloaded,
            speed_bytes_per_sec: (total_downloaded as f64 / elapsed) as u64,
            elapsed: self.start.elapsed(),
            current: self.current.lock().ok().and_then(|c| c.clone()),
        }
    }
}

pub type ProgressCallback = Arc<dyn Fn(DownloadProgress) + Send + Sync>;

fn validate_url(url: &str, allow_http: bool) -> Result<()> {
    let parsed = url::Url::parse(url)
        .with_context(|| t!("core.download.invalid_download_url_2", url = (url)))?;
    match parsed.scheme() {
        "https" => Ok(()),
        "http" => {
            // Only loopback tests or explicitly user-approved sources may use HTTP.
            let loopback = parsed
                .host_str()
                .is_some_and(|h| h == "localhost" || h == "127.0.0.1" || h == "::1");
            if allow_http && (loopback || true) {
                Ok(())
            } else {
                bail!(
                    "{}",
                    t!(
                        "core.download.security_restriction_only_https_downloads_are",
                        url = (url)
                    )
                )
            }
        }
        other => bail!(
            "{}",
            t!(
                "core.download.unsupported_download_protocol",
                other = (other),
                url = (url)
            )
        ),
    }
}

/// Download all items with bounded concurrency, verifying every hash before
/// the final atomic rename. A cancelled run returns `cancelled: true`.
pub async fn download_all(
    client: &reqwest::Client,
    items: Vec<DownloadItem>,
    options: &DownloadOptions,
    token: &CancellationToken,
    progress: Option<ProgressCallback>,
) -> DownloadSummary {
    let start = Instant::now();
    let total_files = items.len();
    let total_bytes: u64 = items.iter().map(|i| i.size.unwrap_or(0)).sum();
    let shared = Arc::new(SharedProgress {
        total_files,
        completed_files: AtomicUsize::new(0),
        failed_files: AtomicUsize::new(0),
        total_bytes,
        downloaded_bytes: AtomicU64::new(0),
        active_bytes: Mutex::new(BTreeMap::new()),
        start,
        last_emit: Mutex::new(Instant::now() - options.progress_interval),
        current: Mutex::new(None),
    });

    let emit = |force: bool| {
        if let Some(callback) = &progress {
            let mut last = shared.last_emit.lock().unwrap();
            if force || last.elapsed() >= options.progress_interval {
                *last = Instant::now();
                drop(last);
                callback(shared.snapshot());
            }
        }
    };

    let semaphore = Arc::new(Semaphore::new(options.concurrency.max(1)));
    let mut tasks = Vec::new();
    let mut skipped = 0usize;
    let mut failed = Vec::new();
    let mut bytes_downloaded = 0u64;
    let mut cancelled = false;
    let mut queue: Vec<DownloadItem> = Vec::new();

    // Quick local verification pass (runs in this async task but only small
    // file hashing; callers invoke this off the UI thread).
    for item in items {
        if token.is_cancelled() {
            cancelled = true;
            break;
        }
        if item_verified(&item) {
            skipped += 1;
            shared.completed_files.fetch_add(1, Ordering::Relaxed);
            if let Some(size) = item.size {
                shared.downloaded_bytes.fetch_add(size, Ordering::Relaxed);
            }
            continue;
        }
        queue.push(item);
    }
    emit(true);

    let client = client.clone();
    let options_owned = options.clone();
    let token_owned = token.clone();
    let shared_for_tasks = shared.clone();
    let progress_for_tasks = progress.clone();
    for item in queue {
        let permit = match semaphore.clone().acquire_owned().await {
            Ok(permit) => permit,
            Err(_) => break,
        };
        let client = client.clone();
        let options = options_owned.clone();
        let token = token_owned.clone();
        let shared = shared_for_tasks.clone();
        let progress = progress_for_tasks.clone();
        let handle = tokio::spawn(async move {
            let _permit = permit;
            let result = download_one(&client, &item, &options, &token, &shared).await;
            match result {
                Ok(outcome) => {
                    shared.completed_files.fetch_add(1, Ordering::Relaxed);
                    let size = item.size.unwrap_or(outcome.bytes);
                    shared.downloaded_bytes.fetch_add(size, Ordering::Relaxed);
                    shared
                        .active_bytes
                        .lock()
                        .ok()
                        .map(|mut map| map.remove(&item.dest));
                    if let Some(cb) = &progress {
                        let snapshot = shared.snapshot();
                        let mut last = shared.last_emit.lock().unwrap();
                        if last.elapsed() >= options.progress_interval {
                            *last = Instant::now();
                            drop(last);
                            cb(snapshot);
                        }
                    }
                    Ok((outcome.bytes, item.dest))
                }
                Err(error) => {
                    shared.failed_files.fetch_add(1, Ordering::Relaxed);
                    shared
                        .active_bytes
                        .lock()
                        .ok()
                        .map(|mut map| map.remove(&item.dest));
                    Err((item.dest, error.to_string()))
                }
            }
        });
        tasks.push(handle);
    }

    for task in tasks {
        match task.await {
            Ok(Ok((bytes, _dest))) => {
                bytes_downloaded += bytes;
            }
            Ok(Err((dest, message))) => {
                failed.push((dest, message));
            }
            Err(error) => {
                failed.push((
                    PathBuf::new(),
                    t!("core.download.download_task_error", error = (error)),
                ));
            }
        }
    }
    if token.is_cancelled() {
        cancelled = true;
    }
    emit(true);
    DownloadSummary {
        completed: shared.completed_files.load(Ordering::Relaxed),
        skipped,
        failed,
        cancelled,
        bytes_downloaded,
        elapsed: start.elapsed(),
    }
}

fn item_verified(item: &DownloadItem) -> bool {
    item.dest.is_file()
        && item.size.is_some_and(|size| {
            std::fs::metadata(&item.dest)
                .map(|m| m.len() == size)
                .unwrap_or(false)
        })
        && if !item.sha1.is_empty() {
            sha1_file(&item.dest)
                .map(|actual| actual.eq_ignore_ascii_case(item.sha1.trim()))
                .unwrap_or(false)
        } else if let Some(sha256) = &item.sha256 {
            crate::hash::sha256_file(&item.dest)
                .map(|actual| actual.eq_ignore_ascii_case(sha256.trim()))
                .unwrap_or(false)
        } else {
            false
        }
}

struct SingleOutcome {
    bytes: u64,
}

async fn download_one(
    client: &reqwest::Client,
    item: &DownloadItem,
    options: &DownloadOptions,
    token: &CancellationToken,
    shared: &Arc<SharedProgress>,
) -> Result<SingleOutcome> {
    validate_url(&item.url, options.allow_http)?;
    if !item.sha1.is_empty() {
        parse_sha1(&item.sha1).with_context(|| {
            t!(
                "core.download.invalid_sha_1_for_download_item",
                arg0 = (item.url)
            )
        })?;
    } else if let Some(sha256) = &item.sha256 {
        parse_sha256(sha256).with_context(|| {
            t!(
                "core.download.invalid_sha_256_for_download_item",
                arg0 = (item.url)
            )
        })?;
    } else {
        bail!(
            "{}",
            t!(
                "core.download.refusing_to_download_a_file_without",
                arg0 = (item.url)
            )
        );
    }
    let parent = item.dest.parent().with_context(|| {
        t!(
            "core.download.download_destination_has_no_parent_directory",
            arg0 = (item.dest.display())
        )
    })?;
    tokio::fs::create_dir_all(parent).await?;
    if let Some(name) = item.dest.file_name()
        && let Ok(mut current) = shared.current.lock()
    {
        *current = Some(name.to_string_lossy().into_owned());
    }
    // Check symlinks/escape via base: callers build dest under trusted roots;
    // still reject a destination that is a symlink.
    if let Ok(meta) = std::fs::symlink_metadata(&item.dest)
        && meta.file_type().is_symlink()
    {
        bail!(
            "{}",
            t!(
                "core.download.refusing_to_write_to_symbolic_link",
                arg0 = (item.dest.display())
            )
        );
    }

    let effective_url = match options.mirror_base_url.as_deref() {
        Some(base) if !base.trim().is_empty() => {
            rewrite_for_mirror(&item.url, base).unwrap_or_else(|_| item.url.clone())
        }
        _ => item.url.clone(),
    };
    let mut attempt = 0u32;
    let mut last_error: String;
    loop {
        if token.is_cancelled() {
            bail!("{}", t!("core.download.download_cancelled"));
        }
        match attempt_download(client, &effective_url, item, token, shared).await {
            Ok(bytes) => {
                if !verify_downloaded(item)? {
                    let _ = std::fs::remove_file(part_path(&item.dest));
                    last_error = t!("core.download.hash_or_file_size_verification_failed");
                } else {
                    let tmp = part_path(&item.dest);
                    if let Err(error) = commit_temp_file(&tmp, &item.dest) {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(error)
                            .context(t!("core.download.could_not_move_the_downloaded_file"));
                    }
                    return Ok(SingleOutcome { bytes });
                }
            }
            Err(error) => {
                if token.is_cancelled() {
                    bail!("{}", t!("core.download.download_cancelled"));
                }
                last_error = error.to_string();
                if !error.is_retryable() {
                    return Err(error.into_anyhow());
                }
            }
        }
        attempt += 1;
        if attempt > options.retries {
            return Err(anyhow::anyhow!(
                "{}",
                t!(
                    "core.download.download_failed_after_retries",
                    arg0 = (options.retries),
                    arg1 = (effective_url),
                    arg2 = (last_error)
                )
            ));
        }
        let delay = options.retry_base_delay * 2u32.saturating_pow(attempt - 1);
        // Sleep in small slices so cancellation remains responsive.
        let deadline = Instant::now() + delay;
        while Instant::now() < deadline {
            if token.is_cancelled() {
                bail!("{}", t!("core.download.download_cancelled"));
            }
            tokio::time::sleep(Duration::from_millis(50).min(delay)).await;
        }
    }
}

fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".part");
    dest.with_file_name(name)
}

fn verify_downloaded(item: &DownloadItem) -> Result<bool> {
    let tmp = part_path(&item.dest);
    if let Some(size) = item.size
        && std::fs::metadata(&tmp)?.len() != size
    {
        return Ok(false);
    }
    if !item.sha1.is_empty() {
        return Ok(sha1_file(&tmp)?.eq_ignore_ascii_case(item.sha1.trim()));
    }
    if let Some(sha256) = &item.sha256 {
        return Ok(crate::hash::sha256_file(&tmp)?.eq_ignore_ascii_case(sha256.trim()));
    }
    Ok(false)
}

enum AttemptError {
    Retryable(String),
    Fatal(String),
}

impl AttemptError {
    fn is_retryable(&self) -> bool {
        matches!(self, Self::Retryable(_))
    }
    fn into_anyhow(self) -> anyhow::Error {
        match self {
            Self::Retryable(m) | Self::Fatal(m) => anyhow::anyhow!(m),
        }
    }
}
impl std::fmt::Display for AttemptError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Retryable(m) | Self::Fatal(m) => f.write_str(m),
        }
    }
}

async fn attempt_download(
    client: &reqwest::Client,
    url: &str,
    item: &DownloadItem,
    token: &CancellationToken,
    shared: &Arc<SharedProgress>,
) -> std::result::Result<u64, AttemptError> {
    let tmp = part_path(&item.dest);
    let existing = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    let mut request = client.get(url);
    if existing > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={existing}-"));
    }
    let response = request
        .send()
        .await
        .map_err(|e| AttemptError::Retryable(t!("core.download.network_error", e = (e))))?;
    let status = response.status();
    if status == reqwest::StatusCode::RANGE_NOT_SATISFIABLE && existing > 0 {
        // Local partial file is larger than remote or otherwise unusable; start over.
        let _ = std::fs::remove_file(&tmp);
        return Err(AttemptError::Retryable(t!(
            "core.download.invalid_resume_range_downloading_from_the"
        )));
    }
    if !status.is_success() {
        let message = t!("core.download.server_returned_http", status = (status));
        if status.is_server_error()
            || status == reqwest::StatusCode::TOO_MANY_REQUESTS
            || status == reqwest::StatusCode::REQUEST_TIMEOUT
        {
            return Err(AttemptError::Retryable(message));
        }
        return Err(AttemptError::Fatal(message));
    }
    let resuming = status == reqwest::StatusCode::PARTIAL_CONTENT && existing > 0;
    let mut file = if resuming {
        tokio::fs::OpenOptions::new()
            .append(true)
            .open(&tmp)
            .await
            .map_err(|e| {
                AttemptError::Fatal(t!("core.download.could_not_open_temporary_file", e = (e)))
            })?
    } else {
        tokio::fs::File::create(&tmp).await.map_err(|e| {
            AttemptError::Fatal(t!("core.download.could_not_create_temporary_file", e = (e)))
        })?
    };
    let mut downloaded = if resuming { existing } else { 0 };
    if let Ok(mut map) = shared.active_bytes.lock() {
        map.insert(item.dest.clone(), downloaded);
    }
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if token.is_cancelled() {
            let _ = file.flush().await;
            return Err(AttemptError::Fatal(t!("core.download.download_cancelled")));
        }
        let chunk = chunk.map_err(|e| {
            AttemptError::Retryable(t!("core.download.failed_to_read_data", e = (e)))
        })?;
        file.write_all(&chunk)
            .await
            .map_err(|e| AttemptError::Fatal(t!("core.download.failed_to_write_file", e = (e))))?;
        downloaded += chunk.len() as u64;
        if let Ok(mut map) = shared.active_bytes.lock() {
            map.insert(item.dest.clone(), downloaded);
        }
    }
    file.flush()
        .await
        .map_err(|e| AttemptError::Fatal(t!("core.download.failed_to_flush_file", e = (e))))?;
    file.sync_data()
        .await
        .map_err(|e| AttemptError::Fatal(t!("core.download.failed_to_sync_file", e = (e))))?;
    Ok(downloaded)
}

// ---------------------------------------------------------------------------
// Mojang version download plan
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AssetIndex {
    pub objects: BTreeMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    pub virtual_files: bool,
    #[serde(default)]
    pub map_to_resources: bool,
}

/// Build the complete official download list for a version JSON:
/// client jar, applicable libraries, native classifiers, logging config,
/// asset index and every asset object.
pub fn collect_version_downloads(
    version: &VersionJson,
    versions_dir: &Path,
    libraries_dir: &Path,
    assets_dir: &Path,
    ctx: &RuleContext,
    asset_index: Option<&AssetIndex>,
) -> Result<Vec<DownloadItem>> {
    let mut items = Vec::new();
    let mut push = |url: String, dest: PathBuf, sha1: String, size: Option<u64>, label: String| {
        items.push(DownloadItem {
            url,
            dest,
            sha1,
            size,
            sha256: None,
            label,
        });
    };

    // Client jar
    if let Ok(client) = crate::launch::require_client_download(version) {
        let dest = versions_dir
            .join(&version.id)
            .join(format!("{}.jar", version.id));
        push(
            client.url.clone(),
            dest,
            client.sha1.clone(),
            Some(client.size),
            t!("core.download.client"),
        );
    }

    // Libraries + native classifiers
    let bits = if ctx.arch.eq_ignore_ascii_case("x86") || ctx.arch.eq_ignore_ascii_case("i386") {
        "32"
    } else {
        "64"
    };
    for lib in applicable_libraries(version, ctx) {
        if let Some(artifact) = library_artifact(&lib) {
            if artifact.path.is_empty() {
                continue;
            }
            let dest = safe_join(libraries_dir, &artifact.path)?;
            push(
                artifact.url.clone(),
                dest,
                artifact.sha1.clone(),
                if artifact.size > 0 {
                    Some(artifact.size)
                } else {
                    None
                },
                t!("core.download.library", arg0 = (lib.name)),
            );
        }
        if let (Some(natives), Some(downloads)) = (&lib.natives, &lib.downloads) {
            let template = natives.get(&ctx.os_name).or_else(|| {
                (ctx.os_name == "osx")
                    .then(|| natives.get("macos"))
                    .flatten()
            });
            if let (Some(template), Some(classifiers)) = (template, &downloads.classifiers) {
                let classifier = template.replace("${arch}", bits);
                if let Some(artifact) = classifiers.get(&classifier)
                    && !artifact.path.is_empty()
                {
                    let dest = safe_join(libraries_dir, &artifact.path)?;
                    push(
                        artifact.url.clone(),
                        dest,
                        artifact.sha1.clone(),
                        if artifact.size > 0 {
                            Some(artifact.size)
                        } else {
                            None
                        },
                        t!("core.download.native_library", arg0 = (lib.name)),
                    );
                }
            }
        }
    }

    // Logging configuration
    if let Some(logging) = &version.logging {
        let file = &logging.client.file;
        let dest = safe_join(
            assets_dir,
            &format!(
                "log_configs/{}",
                crate::paths::safe_relative_path(&file.id)?.to_string_lossy()
            ),
        )?;
        push(
            file.url.clone(),
            dest,
            file.sha1.clone(),
            Some(file.size),
            t!("core.download.logging_configuration"),
        );
    }

    // Asset index
    if let Some(index) = &version.asset_index {
        let dest = safe_join(
            assets_dir,
            &format!(
                "indexes/{}.json",
                crate::paths::safe_relative_path(&index.id)?.to_string_lossy()
            ),
        )?;
        push(
            index.url.clone(),
            dest,
            index.sha1.clone(),
            Some(index.size),
            t!("runtime.asset_index"),
        );
        if let Some(parsed) = asset_index {
            for (name, object) in &parsed.objects {
                if object.hash.len() < 2 {
                    continue;
                }
                let prefix = &object.hash[..2];
                let dest = safe_join(assets_dir, &format!("objects/{prefix}/{}", object.hash))?;
                let url = format!(
                    "https://resources.download.minecraft.net/{prefix}/{}",
                    object.hash
                );
                push(
                    url,
                    dest,
                    object.hash.clone(),
                    Some(object.size),
                    t!("core.download.asset", name = (name)),
                );
            }
        }
    }

    Ok(items)
}

pub fn load_asset_index(path: &Path) -> Result<AssetIndex> {
    let bytes = std::fs::read(path)?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Materialize legacy asset layouts: `virtual` writes original names under
/// `assets/virtual/<index>`; `map_to_resources` copies into `game_dir/resources`.
pub fn materialize_legacy_assets(
    index: &AssetIndex,
    assets_dir: &Path,
    game_dir: &Path,
    index_id: &str,
) -> Result<usize> {
    if !index.virtual_files && !index.map_to_resources {
        return Ok(0);
    }
    let mut copied = 0;
    for (name, object) in &index.objects {
        if object.hash.len() < 2 {
            continue;
        }
        let source = safe_join(
            assets_dir,
            &format!("objects/{}/{}", &object.hash[..2], object.hash),
        )?;
        if !source.is_file() {
            continue;
        }
        let targets: Vec<PathBuf> = {
            let mut targets = Vec::new();
            if index.virtual_files {
                targets.push(
                    safe_join(assets_dir, &format!("virtual/{index_id}"))?
                        .join(crate::paths::safe_relative_path(name)?),
                );
            }
            if index.map_to_resources {
                targets.push(
                    safe_join(game_dir, "resources")?.join(crate::paths::safe_relative_path(name)?),
                );
            }
            targets
        };
        for dest in targets {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &dest)?;
            copied += 1;
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    struct TestServer {
        port: u16,
        hits: Arc<AtomicUsize>,
        handle: tokio::task::JoinHandle<()>,
    }

    impl TestServer {
        async fn start(body: Vec<u8>, fail_first: usize, support_range: bool) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let hits = Arc::new(AtomicUsize::new(0));
            let hits_clone = hits.clone();
            let handle = tokio::spawn(async move {
                loop {
                    let Ok((mut socket, _)) = listener.accept().await else {
                        break;
                    };
                    let body = body.clone();
                    let hits = hits_clone.clone();
                    tokio::spawn(async move {
                        let mut buf = vec![0u8; 4096];
                        let Ok(read) = socket.read(&mut buf).await else {
                            return;
                        };
                        let request = String::from_utf8_lossy(&buf[..read]).to_string();
                        let count = hits.fetch_add(1, Ordering::SeqCst) + 1;
                        if count <= fail_first {
                            let _ = socket
                                .write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                            return;
                        }
                        let mut start = 0usize;
                        let mut partial = false;
                        for line in request.lines() {
                            if let Some(value) = line.strip_prefix("Range: bytes=")
                                && let Some(end) = value.strip_suffix('-')
                                && let Ok(offset) = end.trim().parse::<usize>()
                                && support_range
                                && offset < body.len()
                            {
                                start = offset;
                                partial = true;
                            }
                        }
                        if partial {
                            let part = &body[start..];
                            let header = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                                part.len(),
                                start,
                                body.len() - 1,
                                body.len()
                            );
                            let _ = socket.write_all(header.as_bytes()).await;
                            let _ = socket.write_all(part).await;
                        } else {
                            let header = format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            );
                            let _ = socket.write_all(header.as_bytes()).await;
                            let _ = socket.write_all(&body).await;
                        }
                    });
                }
            });
            Self { port, hits, handle }
        }
        fn url(&self, path: &str) -> String {
            format!("http://127.0.0.1:{}{path}", self.port)
        }
    }
    impl Drop for TestServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "qelvo-dl-{name}-{}-{}",
            std::process::id(),
            rand_suffix()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn rand_suffix() -> u128 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    }

    fn sha1_hex(data: &[u8]) -> String {
        use sha1::Digest as _;
        crate::hash::hex(&sha1::Sha1::digest(data))
    }

    fn options() -> DownloadOptions {
        DownloadOptions {
            concurrency: 4,
            retries: 2,
            retry_base_delay: Duration::from_millis(10),
            allow_http: true,
            progress_interval: Duration::from_millis(10),
            mirror_base_url: None,
        }
    }

    #[tokio::test]
    async fn downloads_verifies_and_skips_existing() {
        let server = TestServer::start(b"hello minecraft".to_vec(), 0, true).await;
        let dir = temp_dir("ok");
        let body = b"hello minecraft";
        let dest = dir.join("nested/file.bin");
        let item = DownloadItem::new(server.url("/file"), &dest, sha1_hex(body))
            .with_size(body.len() as u64);
        let client = reqwest::Client::new();
        let token = CancellationToken::new();
        let summary = download_all(&client, vec![item.clone()], &options(), &token, None).await;
        assert!(summary.failed.is_empty(), "{:?}", summary.failed);
        assert_eq!(summary.completed, 1);
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert!(!dir.join("nested/file.bin.part").exists());
        assert_eq!(server.hits.load(Ordering::SeqCst), 1);
        // Second run skips the verified existing file.
        let summary = download_all(&client, vec![item], &options(), &token, None).await;
        assert_eq!(summary.completed, 1);
        assert_eq!(summary.skipped, 1);
        assert_eq!(server.hits.load(Ordering::SeqCst), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn retries_server_errors_and_verifies_hash() {
        let server = TestServer::start(b"retry-body".to_vec(), 2, true).await;
        let dir = temp_dir("retry");
        let dest = dir.join("retry.bin");
        let body = b"retry-body";
        let item = DownloadItem::new(server.url("/flaky"), &dest, sha1_hex(body))
            .with_size(body.len() as u64);
        let client = reqwest::Client::new();
        let summary = download_all(
            &client,
            vec![item],
            &options(),
            &CancellationToken::new(),
            None,
        )
        .await;
        assert!(summary.failed.is_empty(), "{:?}", summary.failed);
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        assert_eq!(server.hits.load(Ordering::SeqCst), 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn resumes_partial_download_with_range() {
        let body = b"0123456789abcdefghij".to_vec();
        let server = TestServer::start(body.clone(), 0, true).await;
        let dir = temp_dir("resume");
        let dest = dir.join("resume.bin");
        // Preseed a partial file with the first 7 bytes.
        std::fs::write(dir.join("resume.bin.part"), &body[..7]).unwrap();
        let item = DownloadItem::new(server.url("/big"), &dest, sha1_hex(&body))
            .with_size(body.len() as u64);
        let client = reqwest::Client::new();
        let summary = download_all(
            &client,
            vec![item],
            &options(),
            &CancellationToken::new(),
            None,
        )
        .await;
        assert!(summary.failed.is_empty(), "{:?}", summary.failed);
        assert_eq!(std::fs::read(&dest).unwrap(), body);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn bad_hash_fails_and_leaves_no_final_file() {
        let server = TestServer::start(b"tampered".to_vec(), 0, true).await;
        let dir = temp_dir("badhash");
        let dest = dir.join("bad.bin");
        let item = DownloadItem::new(server.url("/bad"), &dest, sha1_hex(b"expected")).with_size(8);
        let client = reqwest::Client::new();
        let mut opts = options();
        opts.retries = 1;
        let summary =
            download_all(&client, vec![item], &opts, &CancellationToken::new(), None).await;
        assert!(!summary.failed.is_empty());
        assert!(!dest.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn cancellation_stops_work() {
        let server = TestServer::start(vec![b'x'; 1024], 0, true).await;
        let dir = temp_dir("cancel");
        let dest = dir.join("cancel.bin");
        let token = CancellationToken::new();
        token.cancel();
        let item = DownloadItem::new(server.url("/x"), &dest, sha1_hex(&vec![b'x'; 1024]));
        let client = reqwest::Client::new();
        let summary = download_all(&client, vec![item], &options(), &token, None).await;
        assert!(summary.cancelled);
        assert!(!dest.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn reports_progress_bytes_and_remaining_files() {
        let body = vec![b'a'; 4096];
        let server = TestServer::start(body.clone(), 0, true).await;
        let dir = temp_dir("progress");
        let dest = dir.join("p.bin");
        let item = DownloadItem::new(server.url("/p"), &dest, sha1_hex(&body))
            .with_size(body.len() as u64);
        let client = reqwest::Client::new();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let seen_cb = seen.clone();
        let callback: ProgressCallback = Arc::new(move |p| seen_cb.lock().unwrap().push(p));
        let summary = download_all(
            &client,
            vec![item],
            &options(),
            &CancellationToken::new(),
            Some(callback),
        )
        .await;
        assert!(summary.failed.is_empty());
        let snapshots = seen.lock().unwrap();
        assert!(snapshots.iter().any(|p| p.total_files == 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_plain_http_by_default() {
        assert!(validate_url("http://example.com/file", false).is_err());
        assert!(validate_url("https://example.com/file", false).is_ok());
        assert!(validate_url("ftp://example.com/file", true).is_err());
    }

    #[test]
    fn mirror_rewrite_maps_mojang_hosts_and_keeps_hashes_verified() {
        let lib = rewrite_for_mirror(
            "https://libraries.minecraft.net/com/example/a.jar",
            "https://mirror.example.test",
        )
        .unwrap();
        assert_eq!(lib, "https://mirror.example.test/maven/com/example/a.jar");
        let asset = rewrite_for_mirror(
            "https://resources.download.minecraft.net/ab/abcdef",
            "https://mirror.example.test/",
        )
        .unwrap();
        assert_eq!(asset, "https://mirror.example.test/assets/ab/abcdef");
        let meta = rewrite_for_mirror(
            "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
            "https://mirror.example.test",
        )
        .unwrap();
        assert_eq!(
            meta,
            "https://mirror.example.test/mc/game/version_manifest_v2.json"
        );
        // Non-Mojang URLs are left untouched.
        assert_eq!(
            rewrite_for_mirror(
                "https://api.modrinth.com/v2/project/x",
                "https://mirror.example.test"
            )
            .unwrap(),
            "https://api.modrinth.com/v2/project/x"
        );
        // Plain HTTP mirrors are rejected except loopback.
        assert!(
            rewrite_for_mirror(
                "https://piston-meta.mojang.com/x",
                "http://mirror.example.test"
            )
            .is_err()
        );
        assert!(
            rewrite_for_mirror("https://piston-meta.mojang.com/x", "http://127.0.0.1:8080").is_ok()
        );
    }

    #[test]
    fn options_from_settings_disable_mirror_by_default_and_keep_concurrency() {
        let mut settings = crate::settings::DownloadSettings {
            concurrency: 8,
            mirror_base_url: "https://mirror.example.test".into(),
            ..Default::default()
        };
        let official = DownloadOptions::from_settings(&settings);
        assert_eq!(official.concurrency, 8);
        assert!(official.mirror_base_url.is_none());
        settings.source = crate::settings::DownloadSource::Mirror;
        let mirrored = DownloadOptions::from_settings(&settings);
        assert_eq!(
            mirrored.mirror_base_url.as_deref(),
            Some("https://mirror.example.test")
        );
    }

    #[tokio::test]
    async fn rejects_http_download_when_not_allowed() {
        let server = TestServer::start(b"x".to_vec(), 0, true).await;
        let dir = temp_dir("http-block");
        let dest = dir.join("x.bin");
        let item = DownloadItem::new(server.url("/x"), &dest, sha1_hex(b"x")).with_size(1);
        let mut opts = options();
        opts.allow_http = false;
        let summary = download_all(
            &reqwest::Client::new(),
            vec![item],
            &opts,
            &CancellationToken::new(),
            None,
        )
        .await;
        assert!(!summary.failed.is_empty());
        assert!(!dest.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
