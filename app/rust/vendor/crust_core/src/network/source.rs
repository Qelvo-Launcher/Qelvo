//! Source speed measurement and selection for automatic mirror mode.
//!
//! The downloader asks this module which source to use. It keeps a short-lived
//! cache of measured throughput, probes both sources when no measurement is
//! available, and exposes the split ratio used when a large file is downloaded
//! from both sources at once.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::HttpClient;
use super::mirror::{self, Source, SourceMode, SourceUrl};

const PROBE_BYTES: u64 = 64 * 1024;
const PROBE_TIMEOUT: Duration = Duration::from_secs(6);
const PROBE_READ_TIMEOUT: Duration = Duration::from_secs(8);
const PROBE_TTL: Duration = Duration::from_secs(15 * 60);
const MIN_SPLIT_SHARE: f64 = 0.12;

#[derive(Clone, Copy, Debug)]
pub struct SourceStats {
    pub ok: bool,
    pub bytes_per_second: f64,
    pub range_ok: Option<bool>,
}

impl SourceStats {
    const UNKNOWN: Self = Self {
        ok: false,
        bytes_per_second: 0.0,
        range_ok: None,
    };
}

struct State {
    stats: [SourceStats; 2],
    probed_at: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    stats: [SourceStats::UNKNOWN; 2],
    probed_at: None,
});

pub fn stats() -> [SourceStats; 2] {
    let state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    state.stats
}

pub fn measured() -> bool {
    let state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    state.stats.iter().any(|stats| stats.ok)
}

pub fn has_fresh_probe() -> bool {
    let state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    state
        .probed_at
        .map(|at| at.elapsed() < PROBE_TTL)
        .unwrap_or(false)
}

/// Record a successful transfer. The moving average keeps the preferred source
/// responsive to network changes without letting one outlier flip it forever.
pub fn record_success(source: Source, bytes: u64, elapsed: Duration) {
    let seconds = elapsed.as_secs_f64();
    if bytes == 0 || seconds < 0.001 {
        return;
    }
    let sample = bytes as f64 / seconds;
    {
        let mut state = STATE.lock().unwrap_or_else(|error| error.into_inner());
        let stats = &mut state.stats[source.index()];
        stats.ok = true;
        stats.bytes_per_second = if stats.bytes_per_second <= 0.0 {
            sample
        } else {
            stats.bytes_per_second * 0.65 + sample * 0.35
        };
    }
    refresh_preferred();
}

pub fn record_failure(source: Source) {
    {
        let mut state = STATE.lock().unwrap_or_else(|error| error.into_inner());
        let stats = &mut state.stats[source.index()];
        stats.ok = false;
        stats.bytes_per_second *= 0.5;
    }
    refresh_preferred();
}

pub fn record_range_supported(source: Source, supported: bool) {
    let mut state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    state.stats[source.index()].range_ok = Some(supported);
}

fn refresh_preferred() {
    let state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    let official = state.stats[Source::Official.index()];
    let bmclapi = state.stats[Source::Bmclapi.index()];
    drop(state);

    let best = match (official.ok, bmclapi.ok) {
        (true, false) => Some(Source::Official),
        (false, true) => Some(Source::Bmclapi),
        (true, true) => {
            let official_speed = official.bytes_per_second.max(1.0);
            let bmclapi_speed = bmclapi.bytes_per_second.max(1.0);
            Some(if bmclapi_speed > official_speed {
                Source::Bmclapi
            } else {
                Source::Official
            })
        }
        (false, false) => None,
    };
    if let Some(best) = best {
        mirror::set_preferred(best);
    }
}

/// Probe both sources for the same item and remember which one is faster.
pub async fn probe(http: &HttpClient, candidates: &[SourceUrl], size: Option<u64>) {
    if mirror::mode() != SourceMode::Auto || candidates.len() < 2 || has_fresh_probe() {
        return;
    }
    let target = size
        .map(|size| size.saturating_sub(1).min(PROBE_BYTES - 1))
        .unwrap_or(PROBE_BYTES - 1);
    if target == 0 {
        return;
    }

    let (official, bmclapi) = tokio::join!(
        probe_one(http, &candidates[0].url, target),
        probe_one(http, &candidates[1].url, target),
    );

    let mut any_success = false;
    {
        let mut state = STATE.lock().unwrap_or_else(|error| error.into_inner());
        for (source, result) in [
            (candidates[0].source, official),
            (candidates[1].source, bmclapi),
        ] {
            let stats = &mut state.stats[source.index()];
            match result {
                Some(probe) => {
                    any_success = true;
                    stats.ok = true;
                    stats.bytes_per_second = probe.bytes_per_second;
                    stats.range_ok = Some(probe.range_ok);
                }
                None => {
                    stats.ok = false;
                }
            }
        }
        // Remember the attempt even when both probes fail: repeated 6-second
        // timeouts at the start of every batch would be worse than falling
        // back to the region guess, which real downloads will refine.
        state.probed_at = Some(Instant::now());
    }
    if any_success {
        refresh_preferred();
    }
}

struct Probe {
    bytes_per_second: f64,
    range_ok: bool,
}

async fn probe_one(http: &HttpClient, url: &str, range_end: u64) -> Option<Probe> {
    let request = http
        .inner()
        .get(url)
        .header("Range", format!("bytes=0-{range_end}"))
        .timeout(PROBE_TIMEOUT)
        .send();
    let mut response = tokio::time::timeout(PROBE_TIMEOUT, request)
        .await
        .ok()?
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let range_ok = response.status().as_u16() == 206;
    let expected = range_end + 1;
    let started = Instant::now();
    let mut received = 0u64;
    while received < expected {
        match tokio::time::timeout(PROBE_READ_TIMEOUT, response.chunk()).await {
            Ok(Ok(Some(chunk))) => {
                received += chunk.len() as u64;
            }
            Ok(Ok(None)) | Err(_) | Ok(Err(_)) => break,
        }
    }
    if received == 0 {
        return None;
    }
    let seconds = started.elapsed().as_secs_f64().max(0.001);
    Some(Probe {
        bytes_per_second: received as f64 / seconds,
        range_ok,
    })
}

/// Fraction of a large file that should be fetched from the official source.
/// Returns `None` when combining sources would not help (one source is down,
/// range requests are unsupported, or the split would be too lopsided).
pub fn split_fraction() -> Option<f64> {
    if mirror::mode() != SourceMode::Auto {
        return None;
    }
    let state = STATE.lock().unwrap_or_else(|error| error.into_inner());
    let stats = state.stats;
    drop(state);
    split_fraction_for(stats)
}

fn split_fraction_for(stats: [SourceStats; 2]) -> Option<f64> {
    let official = stats[Source::Official.index()];
    let bmclapi = stats[Source::Bmclapi.index()];

    if !official.ok || !bmclapi.ok {
        return None;
    }
    if official.range_ok == Some(false) || bmclapi.range_ok == Some(false) {
        return None;
    }
    let official_speed = official.bytes_per_second.max(1.0);
    let bmclapi_speed = bmclapi.bytes_per_second.max(1.0);
    let fraction = official_speed / (official_speed + bmclapi_speed);
    if !(MIN_SPLIT_SHARE..=1.0 - MIN_SPLIT_SHARE).contains(&fraction) {
        return None;
    }
    Some(fraction)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(official: f64, bmclapi: f64) -> [SourceStats; 2] {
        [
            SourceStats {
                ok: true,
                bytes_per_second: official,
                range_ok: Some(true),
            },
            SourceStats {
                ok: true,
                bytes_per_second: bmclapi,
                range_ok: Some(true),
            },
        ]
    }

    #[test]
    fn split_ratio_follows_measured_speed() {
        let fraction = split_fraction_for(stats(30.0, 10.0)).expect("both sources are healthy");
        assert!((fraction - 0.75).abs() < 0.001);
        assert_eq!(split_fraction_for(stats(1.0, 100.0)), None);
    }

    #[test]
    fn missing_range_support_disables_split() {
        let mut measured = stats(10.0, 10.0);
        measured[Source::Bmclapi.index()].range_ok = Some(false);
        assert_eq!(split_fraction_for(measured), None);
    }
}
