//! GitHub Releases API client and streaming asset downloader for the pure-Rust updater.

use std::fs;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Duration;

use reqwest::header::{ACCEPT, USER_AGENT};
use serde::Deserialize;

use super::version::{
    CommitRelation, UpdateComparison, compare_release, extract_build_sha, is_exact_build_match,
    is_hex_sha,
};
use super::{
    APP_EXECUTABLE_NAME, AvailableUpdate, CheckOutcome, SHA256SUMS_ASSET, UpdaterConfig,
    macos_app_asset_name,
};

const RELEASES_PAGE_SIZE: usize = 30;
const MAX_RELEASE_PAGES: usize = 5;
const MAX_COMPARE_CHECKS: usize = 5;
const CHECK_TIMEOUT: Duration = Duration::from_secs(15);
const DOWNLOAD_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
const DOWNLOAD_READ_TIMEOUT: Duration = Duration::from_secs(60);

/// Subset of GitHub's `GET /repos/{owner}/{repo}/releases` response.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub target_commitish: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

/// Subset of a GitHub Release asset object.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Deserialize)]
struct CompareResponse {
    #[serde(default)]
    status: String,
    #[serde(default)]
    ahead_by: u64,
    #[serde(default)]
    behind_by: u64,
}

/// Extracts all non-draft, non-prerelease GitHub Releases that include both
/// `Cooee-<tag>-aarch64.app.tar.gz` and `SHA256SUMS`.
#[must_use]
pub(crate) fn collect_desktop_releases(releases: &[GitHubRelease]) -> Vec<AvailableUpdate> {
    releases
        .iter()
        .filter(|rel| !rel.draft && !rel.prerelease)
        .filter_map(|rel| {
            let asset_name = macos_app_asset_name(&rel.tag_name);
            let asset = rel.assets.iter().find(|a| a.name == asset_name)?;
            let sums = rel.assets.iter().find(|a| a.name == SHA256SUMS_ASSET)?;
            let commitish = (!rel.target_commitish.trim().is_empty())
                .then(|| rel.target_commitish.trim().to_owned());
            Some(AvailableUpdate {
                tag: rel.tag_name.clone(),
                target_commitish: commitish,
                asset_name,
                asset_url: asset.browser_download_url.clone(),
                sums_url: sums.browser_download_url.clone(),
                html_url: rel.html_url.clone(),
            })
        })
        .collect()
}

/// Builds a short-timeout HTTP client for GitHub API metadata checks.
pub(crate) fn build_check_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|e| format!("building HTTP client: {e}"))
}

/// Builds a streaming HTTP client for downloading release assets.
pub(crate) fn build_download_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(DOWNLOAD_CONNECT_TIMEOUT)
        .read_timeout(DOWNLOAD_READ_TIMEOUT)
        .build()
        .map_err(|e| format!("building download HTTP client: {e}"))
}

async fn fetch_release_page(
    client: &reqwest::Client,
    base: &str,
    repo: &str,
    user_agent: &str,
    page: usize,
) -> Result<(Vec<GitHubRelease>, bool), String> {
    let url = format!("{base}/repos/{repo}/releases?per_page={RELEASES_PAGE_SIZE}&page={page}");
    let resp = client
        .get(&url)
        .header(USER_AGENT, user_agent)
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("checking GitHub Releases: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("GitHub Releases returned HTTP {status}"));
    }
    let has_next = resp
        .headers()
        .get("link")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|link| link.contains("rel=\"next\""));
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("reading GitHub Releases body: {e}"))?;
    let releases = serde_json::from_slice::<Vec<GitHubRelease>>(&bytes)
        .map_err(|e| format!("decoding GitHub Releases JSON: {e}"))?;
    Ok((releases, has_next))
}

async fn fetch_commit_relation(
    client: &reqwest::Client,
    base: &str,
    repo: &str,
    user_agent: &str,
    current_sha: &str,
    candidate: &AvailableUpdate,
) -> Result<Option<CommitRelation>, String> {
    let candidate_ref = extract_build_sha(&candidate.tag)
        .or_else(|| {
            candidate
                .target_commitish
                .as_deref()
                .map(str::trim)
                .filter(|s| is_hex_sha(s))
        })
        .unwrap_or(candidate.tag.as_str());
    let url = format!("{base}/repos/{repo}/compare/{current_sha}...{candidate_ref}");
    let resp = client
        .get(&url)
        .header(USER_AGENT, user_agent)
        .header(ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("comparing release commit ancestry: {e}"))?;
    if resp.status().as_u16() == 404 {
        return Ok(None);
    }
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("GitHub compare returned HTTP {status}"));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("reading GitHub compare body: {e}"))?;
    let body = serde_json::from_slice::<CompareResponse>(&bytes)
        .map_err(|e| format!("decoding GitHub compare JSON: {e}"))?;
    let relation = match body.status.as_str() {
        "ahead" if body.ahead_by > 0 && body.behind_by == 0 => Some(CommitRelation::Ahead),
        "identical" => Some(CommitRelation::Identical),
        "behind" => Some(CommitRelation::Behind),
        "diverged" => Some(CommitRelation::Diverged),
        _ => None,
    };
    Ok(relation)
}

/// Checks GitHub Releases for a newer desktop release than `cfg.current`.
pub(crate) async fn check_for_update(cfg: &UpdaterConfig) -> Result<CheckOutcome, String> {
    let client = build_check_client()?;
    let base = cfg.api_base.trim_end_matches('/');
    let ua = format!("{APP_EXECUTABLE_NAME}/{}", cfg.current.version);
    let mut first_tag: Option<String> = None;
    let mut compared_count = 0usize;

    'pages: for page in 1..=MAX_RELEASE_PAGES {
        let (releases, has_next) = fetch_release_page(&client, base, &cfg.repo, &ua, page).await?;
        for candidate in collect_desktop_releases(&releases) {
            if first_tag.is_none() {
                first_tag = Some(candidate.tag.clone());
            }
            if is_exact_build_match(
                &cfg.current,
                &candidate.tag,
                candidate.target_commitish.as_deref(),
            ) {
                break 'pages;
            }
            if compared_count >= MAX_COMPARE_CHECKS {
                break 'pages;
            }
            compared_count += 1;
            let relation = match cfg.current.commit_sha.as_deref() {
                Some(cur_sha) => {
                    fetch_commit_relation(&client, base, &cfg.repo, &ua, cur_sha, &candidate)
                        .await?
                }
                None => None,
            };
            if compare_release(
                &cfg.current,
                &candidate.tag,
                candidate.target_commitish.as_deref(),
                relation,
                None,
            ) == UpdateComparison::UpdateAvailable
            {
                return Ok(CheckOutcome::Available(candidate));
            }
        }
        if releases.is_empty() || (!has_next && releases.len() < RELEASES_PAGE_SIZE) {
            break;
        }
    }

    Ok(CheckOutcome::UpToDate {
        latest_tag: first_tag,
    })
}

async fn send_download(
    client: &reqwest::Client,
    url: &str,
    label: &str,
) -> Result<reqwest::Response, String> {
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("downloading {label}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("downloading {label} failed: HTTP {status}"));
    }
    Ok(resp)
}

/// Downloads a small release asset (such as `SHA256SUMS`) into memory.
pub(crate) async fn download_bytes(
    client: &reqwest::Client,
    url: &str,
    label: &str,
) -> Result<Vec<u8>, String> {
    let resp = send_download(client, url, label).await?;
    resp.bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("reading {label}: {e}"))
}

/// Streams a release asset directly to `dest` on disk.
pub(crate) async fn download_to_file(
    client: &reqwest::Client,
    url: &str,
    label: &str,
    dest: &Path,
) -> Result<(), String> {
    let mut resp = send_download(client, url, label).await?;
    let file = fs::File::create(dest).map_err(|e| format!("creating {}: {e}", dest.display()))?;
    let mut writer = BufWriter::new(file);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("reading {label}: {e}"))?
    {
        writer
            .write_all(&chunk)
            .map_err(|e| format!("writing {}: {e}", dest.display()))?;
    }
    writer
        .flush()
        .map_err(|e| format!("flushing {}: {e}", dest.display()))?;
    Ok(())
}
