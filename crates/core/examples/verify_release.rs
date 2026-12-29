//! Manual verification helper: fetch the official Mojang version manifest,
//! select the latest release, verify the version JSON SHA-1, download every
//! official file through the same hash-checking downloader as the launcher, and
//! re-verify each planned file from disk.
//!
//! Usage:
//!   cargo run -p qelvo-core --example verify_release -- /path/to/target-dir

use anyhow::{Context, Result, bail};
use qelvo_core::download::{
    CancellationToken, DownloadItem, DownloadOptions, collect_version_downloads, download_all,
    load_asset_index, materialize_legacy_assets,
};
use qelvo_core::hash::verify_file;
use qelvo_core::manifest::{VersionJson, VersionManifest, VersionSummary};
use qelvo_core::rules::RuleContext;
use std::path::PathBuf;

#[tokio::main]
async fn main() -> Result<()> {
    let root = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "/tmp/opencode/verify-release".into()),
    );
    std::fs::create_dir_all(&root)?;
    let http = reqwest::Client::builder()
        .user_agent("Qelvo-verify/0.1")
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()?;
    let manifest =
        VersionManifest::fetch_or_cache(&http, &root.join("version_manifest_v2.json"), &[]).await?;
    let latest_id = manifest.latest.release.clone();
    let summary: VersionSummary = manifest
        .versions
        .iter()
        .find(|v| v.id == latest_id)
        .cloned()
        .with_context(|| format!("最新正式版 {latest_id} 不在版本清单中"))?;
    println!(
        "latest release: {} type={} releaseTime={} json_sha1={}",
        summary.id,
        summary.version_type,
        summary.release_time,
        summary.sha1.clone().unwrap_or_default()
    );
    let version_json = VersionJson::fetch(&http, &summary.url, summary.sha1.as_deref())
        .await
        .context("版本 JSON 下载或 SHA-1 校验失败")?;
    println!(
        "version json verified by SHA-1: id={} type={} java_major={}",
        version_json.id,
        version_json.version_type,
        version_json.java_major()
    );

    let versions_dir = root.join("versions");
    let libraries_dir = root.join("libraries");
    let assets_dir = root.join("assets");
    let options = DownloadOptions::default();
    let cancel = CancellationToken::new();

    let mut extra_items: Vec<DownloadItem> = Vec::new();
    let mut asset_index = None;
    if let Some(index_ref) = &version_json.asset_index {
        let dest = assets_dir
            .join("indexes")
            .join(format!("{}.json", index_ref.id));
        let item = DownloadItem::new(index_ref.url.clone(), dest.clone(), index_ref.sha1.clone())
            .with_size(index_ref.size)
            .with_label("资源索引");
        let sum = download_all(&http, vec![item.clone()], &options, &cancel, None).await;
        if sum.cancelled {
            bail!("资源索引下载已取消");
        }
        if !sum.failed.is_empty() {
            bail!("资源索引下载失败：{:?}", sum.failed[0].1);
        }
        let index = load_asset_index(&dest)?;
        println!(
            "asset index {} SHA-1 verified ({} objects)",
            index_ref.id,
            index.objects.len()
        );
        extra_items.push(item);
        asset_index = Some(index);
    }

    let ctx = RuleContext::current();
    let mut items = collect_version_downloads(
        &version_json,
        &versions_dir,
        &libraries_dir,
        &assets_dir,
        &ctx,
        asset_index.as_ref(),
    )?;
    let total_bytes: u64 = items.iter().map(|i| i.size.unwrap_or(0)).sum();
    println!(
        "planned downloads: {} files, ~{} MiB",
        items.len(),
        total_bytes / 1024 / 1024
    );
    let summary_dl = download_all(&http, items.clone(), &options, &cancel, None).await;
    if summary_dl.cancelled {
        bail!("下载已取消");
    }
    if !summary_dl.failed.is_empty() {
        bail!(
            "{} 个文件下载失败：{}",
            summary_dl.failed.len(),
            summary_dl.failed[0].1
        );
    }
    items.extend(extra_items);
    let mut verified = 0usize;
    let mut verified_bytes = 0u64;
    for item in &items {
        if verify_file(&item.dest, Some(&item.sha1), item.size)? {
            verified += 1;
            verified_bytes += std::fs::metadata(&item.dest).map(|m| m.len()).unwrap_or(0);
        } else {
            bail!("落盘后校验失败：{}", item.dest.display());
        }
    }
    if let Some(index) = &asset_index {
        let index_id = version_json
            .asset_index
            .as_ref()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "legacy".into());
        let _ = materialize_legacy_assets(index, &assets_dir, &root, &index_id);
    }
    println!(
        "download complete: completed={} skipped={} verified={}/{} verified_bytes={} downloaded_bytes={} elapsed={:.1}s",
        summary_dl.completed,
        summary_dl.skipped,
        verified,
        items.len(),
        verified_bytes,
        summary_dl.bytes_downloaded,
        summary_dl.elapsed.as_secs_f64()
    );
    Ok(())
}
