use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use super::mirror::{self, Source, SourceMode, SourceUrl};
use super::{Error, HttpClient, source};

const RETRY_ATTEMPTS: u32 = 3;

/// Files smaller than this are cheaper to fetch from a single source; the
/// per-request overhead of combining both sources would dominate.
const SPLIT_MIN_SIZE: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadItem {
    pub url: String,
    /// Equivalent BMCLAPI URL when this file is mirrored. Keeping it separate
    /// from `url` lets the downloader choose or combine sources per file.
    pub mirror_url: Option<String>,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub executable: bool,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub downloaded: u64,
    pub total: u64,
    pub files_done: usize,
    pub files_total: usize,
    pub label: String,
    /// Absolute path of the file that triggered this update.
    pub path: String,
    /// Display name of the file that triggered this update.
    pub file: String,
    pub file_downloaded: u64,
    pub file_total: u64,
    pub file_done: bool,
}

pub type ProgressHandler = Arc<dyn Fn(&Progress) + Send + Sync>;

#[derive(Debug, Clone)]
pub struct Downloader {
    http: HttpClient,
    concurrency: usize,
}

struct Counters {
    downloaded: AtomicU64,
    total: AtomicU64,
    files_done: AtomicUsize,
    files_total: usize,
}

struct Job {
    item: DownloadItem,
    candidates: Vec<SourceUrl>,
    primary: usize,
}

trait Sink: Sync {
    fn bytes(&self, count: u64);
    fn size(&self, total: u64);
}

struct AttemptSink<'a> {
    counters: &'a Counters,
    item: &'a DownloadItem,
    on_progress: &'a ProgressHandler,
    announced: AtomicU64,
    file_downloaded: AtomicU64,
}

impl AttemptSink<'_> {
    fn emit(&self, done: bool) {
        let total = self
            .item
            .size
            .unwrap_or_else(|| self.announced.load(Ordering::Relaxed));
        (self.on_progress)(&self.counters.snapshot_file(
            &self.item.label,
            &self.item.path,
            self.file_downloaded.load(Ordering::Relaxed),
            total,
            done,
        ));
    }
}

impl Sink for AttemptSink<'_> {
    fn bytes(&self, count: u64) {
        self.counters.downloaded.fetch_add(count, Ordering::Relaxed);
        self.file_downloaded.fetch_add(count, Ordering::Relaxed);
        self.emit(false);
    }

    fn size(&self, total: u64) {
        if self.item.size.is_none() {
            self.counters.total.fetch_add(total, Ordering::Relaxed);
            self.announced.fetch_add(total, Ordering::Relaxed);
        }
        self.emit(false);
    }
}

/// Progress sink shared by the two halves of a split download. `file_downloaded`
/// is shared so the UI sees one continuous per-file progress value.
struct SplitSink<'a> {
    counters: &'a Counters,
    item: &'a DownloadItem,
    on_progress: &'a ProgressHandler,
    file_downloaded: &'a AtomicU64,
}

impl SplitSink<'_> {
    fn emit(&self) {
        let total = self.item.size.unwrap_or(0);
        (self.on_progress)(&self.counters.snapshot_file(
            &self.item.label,
            &self.item.path,
            self.file_downloaded.load(Ordering::Relaxed),
            total,
            false,
        ));
    }
}

impl Sink for SplitSink<'_> {
    fn bytes(&self, count: u64) {
        self.counters.downloaded.fetch_add(count, Ordering::Relaxed);
        self.file_downloaded.fetch_add(count, Ordering::Relaxed);
        self.emit();
    }

    fn size(&self, _total: u64) {
        // Split downloads always know the final size from `DownloadItem`.
    }
}

impl Downloader {
    pub fn new(http: HttpClient, concurrency: usize) -> Self {
        Self {
            http,
            concurrency: concurrency.clamp(1, 64),
        }
    }

    pub async fn download_all(
        &self,
        items: Vec<DownloadItem>,
        on_progress: ProgressHandler,
    ) -> Result<(), Error> {
        let failures = self.run(items, on_progress).await?;
        match failures.into_iter().next() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }

    pub async fn download_all_lenient(
        &self,
        items: Vec<DownloadItem>,
        on_progress: ProgressHandler,
    ) -> Result<Vec<Error>, Error> {
        self.run(items, on_progress).await
    }

    async fn run(
        &self,
        items: Vec<DownloadItem>,
        on_progress: ProgressHandler,
    ) -> Result<Vec<Error>, Error> {
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let counters = Arc::new(Counters {
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(items.iter().filter_map(|i| i.size).sum()),
            files_done: AtomicUsize::new(0),
            files_total: items.len(),
        });
        let jobs = self.prepare_jobs(&items).await;
        let semaphore = Arc::new(Semaphore::new(self.concurrency));
        let mut tasks = JoinSet::new();

        for job in jobs {
            let permit = semaphore
                .clone()
                .acquire_owned()
                .await
                .expect("semaphore closed");
            let http = self.http.clone();
            let counters = counters.clone();
            let on_progress = on_progress.clone();
            tasks.spawn(async move {
                let _permit = permit;
                let result = download_with_retry(&http, &job, &counters, &on_progress).await;
                counters.files_done.fetch_add(1, Ordering::Relaxed);
                let (file_downloaded, file_total, file_done) = match &result {
                    Ok((downloaded, total)) => (*downloaded, *total, true),
                    Err(_) => (0, job.item.size.unwrap_or(0), false),
                };
                on_progress(&counters.snapshot_file(
                    &job.item.label,
                    &job.item.path,
                    file_downloaded,
                    file_total,
                    file_done,
                ));
                result.map(|_| ())
            });
        }

        let mut failures = Vec::new();
        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok(Ok(())) => {}
                Ok(Err(error)) => failures.push(error),
                Err(error) => return Err(Error::Join(error)),
            }
        }
        Ok(failures)
    }

    /// Resolve each file to one or two source URLs, probe once per batch when
    /// automatic mode is active, and distribute files so both sources can be
    /// used together when it improves throughput.
    async fn prepare_jobs(&self, items: &[DownloadItem]) -> Vec<Job> {
        let mut candidates: Vec<Vec<SourceUrl>> = items
            .iter()
            .map(|item| mirror::candidates(&item.url, item.mirror_url.as_deref()))
            .collect();

        if mirror::mode() == SourceMode::Auto
            && let Some(index) = candidates
                .iter()
                .enumerate()
                .filter(|(_, list)| list.len() > 1)
                .max_by_key(|(index, _)| items[*index].size.unwrap_or(0))
                .map(|(index, _)| index)
        {
            source::probe(&self.http, &candidates[index], items[index].size).await;
        }

        let stats = source::stats();
        let share = source_share(stats);
        let preferred = mirror::preferred();
        let mut assigned_official = 0u64;
        let mut assigned_bmclapi = 0u64;
        let mut jobs = Vec::with_capacity(items.len());

        for (item, urls) in items.iter().cloned().zip(candidates.drain(..)) {
            let primary = choose_primary(
                &urls,
                item.size,
                share,
                preferred,
                &mut assigned_official,
                &mut assigned_bmclapi,
            );
            jobs.push(Job {
                item,
                candidates: urls,
                primary,
            });
        }
        jobs
    }
}

/// Share of mirrorable bytes that should go to the official source, plus
/// whether using both sources is worthwhile.
fn source_share(stats: [source::SourceStats; 2]) -> (f64, bool) {
    let official = stats[Source::Official.index()];
    let bmclapi = stats[Source::Bmclapi.index()];
    match (official.ok, bmclapi.ok) {
        (true, true) => {
            let official_speed = official.bytes_per_second.max(1.0);
            let bmclapi_speed = bmclapi.bytes_per_second.max(1.0);
            let share = official_speed / (official_speed + bmclapi_speed);
            if !(0.12..=0.88).contains(&share) {
                (if share >= 0.5 { 1.0 } else { 0.0 }, false)
            } else {
                (share, true)
            }
        }
        (true, false) => (1.0, false),
        (false, true) => (0.0, false),
        (false, false) => (0.5, false),
    }
}

fn choose_primary(
    candidates: &[SourceUrl],
    size: Option<u64>,
    (share, combine): (f64, bool),
    preferred: Source,
    assigned_official: &mut u64,
    assigned_bmclapi: &mut u64,
) -> usize {
    let Some(official_index) = candidates
        .iter()
        .position(|candidate| candidate.source == Source::Official)
    else {
        return 0;
    };
    let Some(bmclapi_index) = candidates
        .iter()
        .position(|candidate| candidate.source == Source::Bmclapi)
    else {
        return official_index;
    };

    if !combine {
        return candidates
            .iter()
            .position(|candidate| candidate.source == preferred)
            .unwrap_or(official_index);
    }

    let bytes = size.unwrap_or(512 * 1024) as f64;
    let official_load = (*assigned_official as f64 + bytes) / share.max(0.01);
    let bmclapi_load = (*assigned_bmclapi as f64 + bytes) / (1.0 - share).max(0.01);
    if official_load <= bmclapi_load {
        *assigned_official += bytes as u64;
        official_index
    } else {
        *assigned_bmclapi += bytes as u64;
        bmclapi_index
    }
}

impl Counters {
    fn snapshot_file(
        &self,
        label: &str,
        path: &Path,
        file_downloaded: u64,
        file_total: u64,
        file_done: bool,
    ) -> Progress {
        Progress {
            downloaded: self.downloaded.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
            files_done: self.files_done.load(Ordering::Relaxed),
            files_total: self.files_total,
            label: label.to_owned(),
            path: path.display().to_string(),
            file: display_name(path),
            file_downloaded,
            file_total,
            file_done,
        }
    }
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

async fn download_with_retry(
    http: &HttpClient,
    job: &Job,
    counters: &Arc<Counters>,
    on_progress: &ProgressHandler,
) -> Result<(u64, u64), Error> {
    let mut last_error = None;
    let mut try_split = job.candidates.len() > 1
        && job.item.size.is_some_and(|size| size >= SPLIT_MIN_SIZE)
        && source::split_fraction().is_some();

    for attempt in 1..=RETRY_ATTEMPTS {
        let index = (job.primary + attempt as usize - 1) % job.candidates.len();
        let candidate = &job.candidates[index];

        if try_split {
            try_split = false;
            match download_split(http, &job.item, &job.candidates, counters, on_progress).await {
                Ok(result) => return Ok(result),
                Err(_) => {
                    // Split downloads already rolled back their byte counters
                    // and removed their partial files. Fall through to a normal
                    // single-source attempt; its error (if any) is kept below.
                }
            }
        }

        let sink = AttemptSink {
            counters,
            item: &job.item,
            on_progress,
            announced: AtomicU64::new(0),
            file_downloaded: AtomicU64::new(0),
        };
        let started = Instant::now();
        match download_once(http, &job.item, &candidate.url, Some(&sink)).await {
            Ok(_) => {
                let downloaded = sink.file_downloaded.load(Ordering::Relaxed);
                let total = job
                    .item
                    .size
                    .unwrap_or_else(|| sink.announced.load(Ordering::Relaxed));
                source::record_success(candidate.source, downloaded, started.elapsed());
                return Ok((downloaded, total));
            }
            Err(error) => {
                let downloaded = sink.file_downloaded.load(Ordering::Relaxed);
                counters.downloaded.fetch_sub(downloaded, Ordering::Relaxed);
                counters
                    .total
                    .fetch_sub(sink.announced.load(Ordering::Relaxed), Ordering::Relaxed);
                source::record_failure(candidate.source);
                last_error = Some(error);
                if attempt < RETRY_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(500 * attempt as u64)).await;
                }
            }
        }
    }
    Err(Error::Download {
        url: job.item.url.clone(),
        attempts: RETRY_ATTEMPTS,
        source: Box::new(last_error.expect("at least one attempt")),
    })
}

async fn download_once(
    http: &HttpClient,
    item: &DownloadItem,
    url: &str,
    sink: Option<&dyn Sink>,
) -> Result<u64, Error> {
    if let Some(parent) = item.path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|source| io_error(parent, source))?;
    }
    let mut response = http.inner().get(url).send().await?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(Error::Status {
            status,
            url: url.to_owned(),
        });
    }
    if let Some(sink) = sink
        && let Some(length) = response.content_length()
    {
        sink.size(length);
    }
    let mut file = tokio::fs::File::create(&item.path)
        .await
        .map_err(|source| io_error(&item.path, source))?;
    let mut written = 0u64;
    let result: Result<(), Error> = async {
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk)
                .await
                .map_err(|source| io_error(&item.path, source))?;
            written += chunk.len() as u64;
            if let Some(sink) = sink {
                sink.bytes(chunk.len() as u64);
            }
        }
        file.flush()
            .await
            .map_err(|source| io_error(&item.path, source))?;
        Ok(())
    }
    .await;
    drop(file);
    if let Err(error) = result {
        let _ = tokio::fs::remove_file(&item.path).await;
        return Err(error);
    }
    if item.executable {
        set_executable(&item.path).await?;
    }
    Ok(written)
}

/// Download a large file from both sources at once using HTTP range requests.
/// If either side cannot honour a range request, the caller falls back to a
/// normal single-source download.
async fn download_split(
    http: &HttpClient,
    item: &DownloadItem,
    candidates: &[SourceUrl],
    counters: &Arc<Counters>,
    on_progress: &ProgressHandler,
) -> Result<(u64, u64), Error> {
    let total = item.size.unwrap_or(0);
    if total < 2 {
        return Err(Error::Incomplete {
            url: item.url.clone(),
            expected: total,
            actual: 0,
        });
    }
    let fraction = source::split_fraction().ok_or_else(|| Error::RangeUnsupported {
        status: 0,
        url: item.url.clone(),
    })?;
    let Some(official) = candidates
        .iter()
        .find(|candidate| candidate.source == Source::Official)
    else {
        return Err(Error::RangeUnsupported {
            status: 0,
            url: item.url.clone(),
        });
    };
    let Some(bmclapi) = candidates
        .iter()
        .find(|candidate| candidate.source == Source::Bmclapi)
    else {
        return Err(Error::RangeUnsupported {
            status: 0,
            url: item.url.clone(),
        });
    };

    let split_at = ((total as f64 * fraction).round() as u64).clamp(1, total - 1);
    let part0 = part_path(&item.path, 0);
    let part1 = part_path(&item.path, 1);
    let file_downloaded = AtomicU64::new(0);
    let sink0 = SplitSink {
        counters,
        item,
        on_progress,
        file_downloaded: &file_downloaded,
    };
    let sink1 = SplitSink {
        counters,
        item,
        on_progress,
        file_downloaded: &file_downloaded,
    };

    let (first, second) = tokio::join!(
        download_range(http, &official.url, &part0, 0, split_at - 1, &sink0),
        download_range(
            http,
            &bmclapi.url,
            &part1,
            split_at,
            total - 1,
            &sink1,
        ),
    );

    let rollback = || {
        counters
            .downloaded
            .fetch_sub(file_downloaded.load(Ordering::Relaxed), Ordering::Relaxed);
        let _ = std::fs::remove_file(&part0);
        let _ = std::fs::remove_file(&part1);
    };

    match (first, second) {
        (Ok((first_bytes, first_elapsed)), Ok((second_bytes, second_elapsed))) => {
            if first_bytes + second_bytes != total {
                rollback();
                let _ = tokio::fs::remove_file(&item.path).await;
                return Err(Error::Incomplete {
                    url: item.url.clone(),
                    expected: total,
                    actual: first_bytes + second_bytes,
                });
            }
            if let Err(error) = concat_parts(&[part0.clone(), part1.clone()], &item.path).await {
                rollback();
                let _ = tokio::fs::remove_file(&item.path).await;
                return Err(error);
            }
            match tokio::fs::metadata(&item.path).await {
                Ok(metadata) if metadata.len() == total => {}
                Ok(metadata) => {
                    rollback();
                    let _ = tokio::fs::remove_file(&item.path).await;
                    return Err(Error::Incomplete {
                        url: item.url.clone(),
                        expected: total,
                        actual: metadata.len(),
                    });
                }
                Err(error) => {
                    rollback();
                    let _ = tokio::fs::remove_file(&item.path).await;
                    return Err(io_error(&item.path, error));
                }
            }
            let _ = tokio::fs::remove_file(&part0).await;
            let _ = tokio::fs::remove_file(&part1).await;
            if item.executable
                && let Err(error) = set_executable(&item.path).await
            {
                rollback();
                let _ = tokio::fs::remove_file(&item.path).await;
                return Err(error);
            }
            source::record_success(Source::Official, first_bytes, first_elapsed);
            source::record_success(Source::Bmclapi, second_bytes, second_elapsed);
            Ok((total, total))
        }
        (Err(first_error), second) => {
            rollback();
            mark_split_error(Source::Official, &first_error);
            match second {
                Ok((second_bytes, second_elapsed)) => {
                    source::record_success(Source::Bmclapi, second_bytes, second_elapsed);
                }
                Err(second_error) => mark_split_error(Source::Bmclapi, &second_error),
            }
            Err(first_error)
        }
        (first, Err(second_error)) => {
            rollback();
            mark_split_error(Source::Bmclapi, &second_error);
            if let Ok((first_bytes, first_elapsed)) = first {
                source::record_success(Source::Official, first_bytes, first_elapsed);
            }
            Err(second_error)
        }
    }
}

fn mark_split_error(source: Source, error: &Error) {
    match error {
        Error::RangeUnsupported { .. } | Error::Incomplete { .. } => {
            source::record_range_supported(source, false);
        }
        _ => source::record_failure(source),
    }
}

async fn download_range(
    http: &HttpClient,
    url: &str,
    path: &Path,
    start: u64,
    end: u64,
    sink: &dyn Sink,
) -> Result<(u64, Duration), Error> {
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|source| io_error(parent, source))?;
    }
    let started = Instant::now();
    let mut response = http
        .inner()
        .get(url)
        .header("Range", format!("bytes={start}-{end}"))
        .send()
        .await?;
    let status = response.status().as_u16();
    if status != 206 {
        return Err(Error::RangeUnsupported {
            status,
            url: url.to_owned(),
        });
    }
    if let Some(range) = response.headers().get(reqwest::header::CONTENT_RANGE)
        && let Ok(range) = range.to_str()
        && !range.starts_with(&format!("bytes {start}-"))
    {
        return Err(Error::RangeUnsupported {
            status,
            url: url.to_owned(),
        });
    }
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|source| io_error(path, source))?;
    let expected = end - start + 1;
    let mut written = 0u64;
    let result: Result<(), Error> = async {
        while let Some(chunk) = response.chunk().await? {
            file.write_all(&chunk)
                .await
                .map_err(|source| io_error(path, source))?;
            written += chunk.len() as u64;
            sink.bytes(chunk.len() as u64);
        }
        file.flush()
            .await
            .map_err(|source| io_error(path, source))?;
        Ok(())
    }
    .await;
    drop(file);
    if let Err(error) = result {
        let _ = tokio::fs::remove_file(path).await;
        return Err(error);
    }
    if written != expected {
        let _ = tokio::fs::remove_file(path).await;
        return Err(Error::Incomplete {
            url: url.to_owned(),
            expected,
            actual: written,
        });
    }
    Ok((written, started.elapsed()))
}

async fn concat_parts(parts: &[PathBuf], destination: &Path) -> Result<(), Error> {
    let mut output = tokio::fs::File::create(destination)
        .await
        .map_err(|source| io_error(destination, source))?;
    for part in parts {
        let mut input = tokio::fs::File::open(part)
            .await
            .map_err(|source| io_error(part, source))?;
        tokio::io::copy(&mut input, &mut output)
            .await
            .map_err(|source| io_error(destination, source))?;
    }
    output
        .flush()
        .await
        .map_err(|source| io_error(destination, source))?;
    Ok(())
}

fn part_path(path: &Path, index: usize) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(format!(".qelvo-part{index}"));
    path.with_file_name(name)
}

#[cfg(unix)]
async fn set_executable(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::PermissionsExt;
    let metadata = tokio::fs::metadata(path)
        .await
        .map_err(|source| io_error(path, source))?;
    let mut permissions = metadata.permissions();
    permissions.set_mode(permissions.mode() | 0o755);
    tokio::fs::set_permissions(path, permissions)
        .await
        .map_err(|source| io_error(path, source))
}

#[cfg(not(unix))]
async fn set_executable(_path: &Path) -> Result<(), Error> {
    Ok(())
}

fn io_error(path: &Path, source: std::io::Error) -> Error {
    Error::Io {
        path: path.display().to_string(),
        source,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy(official: f64, bmclapi: f64) -> [source::SourceStats; 2] {
        [
            source::SourceStats {
                ok: true,
                bytes_per_second: official,
                range_ok: Some(true),
            },
            source::SourceStats {
                ok: true,
                bytes_per_second: bmclapi,
                range_ok: Some(true),
            },
        ]
    }

    fn urls() -> Vec<SourceUrl> {
        vec![
            SourceUrl {
                source: Source::Official,
                url: "https://example.com/a".to_owned(),
            },
            SourceUrl {
                source: Source::Bmclapi,
                url: "https://mirror.example.com/a".to_owned(),
            },
        ]
    }

    #[test]
    fn splits_mirrorable_bytes_in_proportion_to_speed() {
        let (share, combine) = source_share(healthy(30.0, 10.0));
        assert!(combine);
        assert!((share - 0.75).abs() < 0.001);

        let (share, combine) = source_share(healthy(100.0, 1.0));
        assert!(!combine);
        assert_eq!(share, 1.0);
    }

    #[test]
    fn balances_files_across_both_sources() {
        let candidates = urls();
        let (share, combine) = source_share(healthy(10.0, 10.0));
        let mut official = 0u64;
        let mut bmclapi = 0u64;
        let mut official_count = 0;
        for _ in 0..10 {
            let index = choose_primary(
                &candidates,
                Some(1024),
                (share, combine),
                Source::Official,
                &mut official,
                &mut bmclapi,
            );
            if index == 0 {
                official_count += 1;
            }
        }
        assert_eq!(official_count, 5);
    }

    #[test]
    fn builds_part_paths_next_to_the_target() {
        let path = Path::new("/tmp/libraries/client.jar");
        assert_eq!(
            part_path(path, 0),
            PathBuf::from("/tmp/libraries/client.jar.qelvo-part0")
        );
    }
}
