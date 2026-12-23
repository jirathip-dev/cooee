//! Size-verified resumable downloader for `WhisperKit` models and companion Hugging Face
//! tokenizer files (so Swift never performs network I/O).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use cooee_voice::{self, SpeechStore};
use tokio::io::AsyncWriteExt;

use super::SpeechDownloadListener;
use super::tree::{FileSpec, fetch_model_files, fetch_tokenizer_files};
use crate::{FfiError, runtime};

const DEFAULT_HF_ENDPOINT: &str = "https://huggingface.co";

static PART_SEQ: AtomicU64 = AtomicU64::new(1);
static ROOT_LOCKS: LazyLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

struct ProgressState<'a> {
    done_bytes: u64,
    total_bytes: u64,
    last_pct: u32,
    listener: Option<&'a dyn SpeechDownloadListener>,
}

/// Removes an in-flight `.part.<pid>.<seq>` file if dropped before rename completes (error or cancel).
struct PartGuard(Option<PathBuf>);

impl PartGuard {
    fn new(path: PathBuf) -> Self {
        Self(Some(path))
    }

    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for PartGuard {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            drop(std::fs::remove_file(path));
        }
    }
}

fn lock_for_root(root: &Path) -> Arc<tokio::sync::Mutex<()>> {
    drop(std::fs::create_dir_all(root));
    let key = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let mut map = ROOT_LOCKS.lock().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(
        map.entry(key)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
    )
}

pub(super) fn parse_endpoint(raw: Option<&str>) -> Result<String, FfiError> {
    let url = raw.unwrap_or(DEFAULT_HF_ENDPOINT);
    let parsed = reqwest::Url::parse(url).map_err(|_| FfiError::BadUrl { url: url.into() })?;
    let valid_scheme = matches!(parsed.scheme(), "http" | "https");
    if !valid_scheme
        || parsed.host_str().is_none()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(FfiError::BadUrl { url: url.into() });
    }
    Ok(url.trim_end_matches('/').to_owned())
}

pub(super) async fn download_all(
    http: &reqwest::Client,
    store: &SpeechStore,
    variant: &cooee_voice::SpeechVariant,
    base: &str,
    listener: Option<&dyn SpeechDownloadListener>,
) -> Result<PathBuf, FfiError> {
    let (owner, repo_name, name) =
        SpeechStore::validate_variant(variant).map_err(|why| FfiError::Local { why })?;
    let root_lock = lock_for_root(store.root());
    let _root_guard = root_lock.lock().await;
    if let Some(ready) = store.ready_dir(variant) {
        if let Some(l) = listener {
            runtime::blocking(|| l.on_progress(1.0));
        }
        return Ok(ready);
    }

    let repo = format!("{owner}/{repo_name}");
    let files = fetch_model_files(http, store, variant, base, &repo, name).await?;
    let total_bytes: u64 = files.iter().filter_map(|f| f.expected_size).sum();
    let mut progress = ProgressState {
        done_bytes: 0,
        total_bytes,
        last_pct: 0,
        listener,
    };

    download_batch(http, base, &repo, &files, Some(&mut progress)).await?;
    verify_files(&files).await?;

    let model_dir = store
        .model_dir(variant)
        .map_err(|why| FfiError::Local { why })?;
    let tokenizer_repo = provision_tokenizer(http, store, variant, &model_dir, base).await?;

    let dir = store
        .mark_fetched_with_tokenizer(variant, tokenizer_repo)
        .map_err(|why| FfiError::Local { why })?;
    store.prune_others(variant).ok();
    if let Some(l) = listener {
        runtime::blocking(|| l.on_progress(1.0));
    }
    Ok(dir)
}

async fn provision_tokenizer(
    http: &reqwest::Client,
    store: &SpeechStore,
    variant: &cooee_voice::SpeechVariant,
    model_dir: &Path,
    base: &str,
) -> Result<Option<&'static str>, FfiError> {
    if SpeechStore::has_local_tokenizer_files(model_dir) {
        return Ok(None);
    }
    let repo = SpeechStore::infer_tokenizer_repo(&variant.name, model_dir);
    let files = fetch_tokenizer_files(http, store, base, repo).await?;
    download_batch(http, base, repo, &files, None).await?;
    verify_files(&files).await?;
    let tok_dir = store
        .tokenizer_repo_dir(repo)
        .map_err(|why| FfiError::Local { why })?;
    if !SpeechStore::has_local_tokenizer_files(&tok_dir) {
        return Err(FfiError::Local {
            why: format!("offline tokenizer files missing after download for {repo}"),
        });
    }
    Ok(Some(repo))
}

async fn download_batch(
    http: &reqwest::Client,
    base: &str,
    repo: &str,
    files: &[FileSpec],
    mut progress: Option<&mut ProgressState<'_>>,
) -> Result<(), FfiError> {
    let total_files = u64::try_from(files.len()).unwrap_or(1);
    for (idx, spec) in files.iter().enumerate() {
        if already_complete(&spec.local_path, spec.expected_size).await {
            if let Some(p) = progress.as_deref_mut() {
                p.done_bytes = p.done_bytes.saturating_add(spec.expected_size.unwrap_or(0));
            }
        } else {
            let url = format!("{base}/{repo}/resolve/main/{}", spec.remote_path);
            download_one(
                http,
                &url,
                &spec.local_path,
                spec.expected_size,
                progress.as_deref_mut(),
            )
            .await?;
        }
        if let Some(p) = progress.as_deref_mut()
            && p.total_bytes == 0
        {
            let done_files = u64::try_from(idx.saturating_add(1)).unwrap_or(total_files);
            emit_progress(
                p.listener,
                progress_fraction(done_files, total_files),
                &mut p.last_pct,
            );
        }
    }
    Ok(())
}

async fn already_complete(path: &Path, expected_size: Option<u64>) -> bool {
    let Some(expected) = expected_size else {
        return false;
    };
    tokio::fs::metadata(path)
        .await
        .is_ok_and(|meta| meta.is_file() && meta.len() == expected)
}

async fn download_one(
    http: &reqwest::Client,
    url: &str,
    local_path: &Path,
    expected_size: Option<u64>,
    progress: Option<&mut ProgressState<'_>>,
) -> Result<(), FfiError> {
    if let Some(parent) = local_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| FfiError::Local { why: e.to_string() })?;
    }
    let mut resp = http.get(url).send().await?;
    let status = resp.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(FfiError::Http {
            status,
            text: format!("failed to download speech file {url}"),
        });
    }
    let content_length = resp.content_length();
    let part = part_path(local_path);
    let mut guard = PartGuard::new(part.clone());
    let written = stream_to_part(&mut resp, &part, progress).await?;
    if let Some(expected) = expected_size
        && written != expected
    {
        return Err(FfiError::Local {
            why: format!("incomplete speech file {url}: got {written} bytes, expected {expected}"),
        });
    }
    if let Some(expected) = content_length
        && written != expected
    {
        return Err(FfiError::Local {
            why: format!(
                "truncated speech file {url}: got {written} bytes, content-length {expected}"
            ),
        });
    }
    tokio::fs::rename(&part, local_path)
        .await
        .map_err(|e| FfiError::Local { why: e.to_string() })?;
    guard.disarm();
    Ok(())
}

async fn stream_to_part(
    resp: &mut reqwest::Response,
    part: &Path,
    mut progress: Option<&mut ProgressState<'_>>,
) -> Result<u64, FfiError> {
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(part)
        .await
        .map_err(|e| FfiError::Local { why: e.to_string() })?;
    let mut written: u64 = 0;
    while let Some(chunk) = resp.chunk().await? {
        file.write_all(&chunk)
            .await
            .map_err(|e| FfiError::Local { why: e.to_string() })?;
        let chunk_len = u64::try_from(chunk.len()).unwrap_or(0);
        written = written.saturating_add(chunk_len);
        if let Some(p) = progress.as_deref_mut() {
            p.done_bytes = p.done_bytes.saturating_add(chunk_len);
            if p.total_bytes > 0 {
                emit_progress(
                    p.listener,
                    progress_fraction(p.done_bytes, p.total_bytes),
                    &mut p.last_pct,
                );
            }
        }
    }
    file.flush()
        .await
        .map_err(|e| FfiError::Local { why: e.to_string() })?;
    Ok(written)
}

async fn verify_files(files: &[FileSpec]) -> Result<(), FfiError> {
    for spec in files {
        let meta = tokio::fs::metadata(&spec.local_path)
            .await
            .map_err(|e| FfiError::Local {
                why: format!(
                    "missing downloaded speech file {}: {e}",
                    spec.local_path.display()
                ),
            })?;
        if !meta.is_file() {
            return Err(FfiError::Local {
                why: format!("speech path {} is not a file", spec.local_path.display()),
            });
        }
        if let Some(expected) = spec.expected_size
            && meta.len() != expected
        {
            return Err(FfiError::Local {
                why: format!(
                    "speech file {} size mismatch: got {}, expected {expected}",
                    spec.local_path.display(),
                    meta.len()
                ),
            });
        }
    }
    Ok(())
}

fn part_path(path: &Path) -> PathBuf {
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut s = path.as_os_str().to_os_string();
    s.push(format!(".part.{}.{seq}", std::process::id()));
    PathBuf::from(s)
}

fn emit_progress(listener: Option<&dyn SpeechDownloadListener>, frac: f64, last_pct: &mut u32) {
    let Some(l) = listener else { return };
    let pct = (frac * 100.0).clamp(0.0, 100.0);
    let bucket = (0_u32..=100).find(|&n| f64::from(n) >= pct).unwrap_or(100);
    if bucket > *last_pct {
        *last_pct = bucket;
        runtime::blocking(|| l.on_progress(frac));
    }
}

fn progress_fraction(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 0.0;
    }
    let mut d = done.min(total);
    let mut t = total;
    while t > u64::from(u32::MAX) {
        d >>= 1;
        t >>= 1;
    }
    let d32 = u32::try_from(d).unwrap_or(u32::MAX);
    let t32 = u32::try_from(t.max(1)).unwrap_or(u32::MAX);
    (f64::from(d32) / f64::from(t32)).clamp(0.0, 1.0)
}
