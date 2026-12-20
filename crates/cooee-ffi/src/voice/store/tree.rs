//! Hugging Face Hub tree listing for `WhisperKit` models and companion tokenizer repositories.

use std::path::PathBuf;

use cooee_core::voice::store::{OPTIONAL_TOKENIZER_FILES, REQUIRED_TOKENIZER_FILES};
use cooee_core::voice::{self, SpeechStore};
use serde::Deserialize;

use crate::FfiError;

const MAX_TREE_PAGES: usize = 32;

pub(super) struct FileSpec {
    pub(super) remote_path: String,
    pub(super) local_path: PathBuf,
    pub(super) expected_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct HfTreeEntry {
    #[serde(rename = "type")]
    kind: String,
    path: String,
    #[serde(default)]
    size: Option<u64>,
}

pub(super) async fn fetch_model_files(
    http: &reqwest::Client,
    store: &SpeechStore,
    variant: &voice::SpeechVariant,
    base: &str,
    repo: &str,
    name: &str,
) -> Result<Vec<FileSpec>, FfiError> {
    let prefix = format!("{name}/");
    let start_url = format!("{base}/api/models/{repo}/tree/main/{name}?recursive=true");
    let entries = fetch_tree_entries(http, base, start_url, name).await?;
    let mut out = Vec::new();
    for entry in entries {
        if entry.kind != "file" {
            continue;
        }
        let Some(rel) = entry.path.strip_prefix(&prefix) else {
            return Err(FfiError::Local {
                why: format!("unexpected model file path {:?}", entry.path),
            });
        };
        let local_path = store
            .resolve_model_file(variant, rel)
            .map_err(|why| FfiError::Local { why })?;
        out.push(FileSpec {
            remote_path: entry.path,
            local_path,
            expected_size: entry.size,
        });
    }
    if out.is_empty() {
        return Err(FfiError::Local {
            why: format!("no model files found for {name} in {repo}"),
        });
    }
    Ok(out)
}

pub(super) async fn fetch_tokenizer_files(
    http: &reqwest::Client,
    store: &SpeechStore,
    base: &str,
    repo: &str,
) -> Result<Vec<FileSpec>, FfiError> {
    let start_url = format!("{base}/api/models/{repo}/tree/main");
    let entries = fetch_tree_entries(http, base, start_url, repo).await?;
    let mut out = Vec::new();
    for entry in entries {
        if entry.kind != "file" {
            continue;
        }
        let wanted = REQUIRED_TOKENIZER_FILES.contains(&entry.path.as_str())
            || OPTIONAL_TOKENIZER_FILES.contains(&entry.path.as_str());
        if !wanted {
            continue;
        }
        let local_path = store
            .resolve_tokenizer_file(repo, &entry.path)
            .map_err(|why| FfiError::Local { why })?;
        out.push(FileSpec {
            remote_path: entry.path,
            local_path,
            expected_size: entry.size,
        });
    }
    for required in REQUIRED_TOKENIZER_FILES {
        if !out.iter().any(|spec| spec.remote_path == required) {
            return Err(FfiError::Local {
                why: format!("missing required tokenizer file {required} in {repo}"),
            });
        }
    }
    Ok(out)
}

async fn fetch_tree_entries(
    http: &reqwest::Client,
    base: &str,
    start_url: String,
    label: &str,
) -> Result<Vec<HfTreeEntry>, FfiError> {
    let mut next_url = Some(start_url);
    let mut out = Vec::new();
    let mut pages = 0;

    while let Some(url) = next_url.take() {
        pages += 1;
        if pages > MAX_TREE_PAGES {
            return Err(FfiError::Local {
                why: "speech model tree exceeded page limit".into(),
            });
        }
        let resp = http.get(&url).send().await?;
        let status = resp.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(FfiError::Http {
                status,
                text: format!("failed to list speech model {label}"),
            });
        }
        next_url = parse_next_link(resp.headers(), base);
        let bytes = resp.bytes().await?;
        let entries: Vec<HfTreeEntry> =
            serde_json::from_slice(&bytes).map_err(|e| FfiError::Decode { why: e.to_string() })?;
        out.extend(entries);
    }
    Ok(out)
}

fn parse_next_link(headers: &reqwest::header::HeaderMap, base: &str) -> Option<String> {
    let raw = headers.get("link")?.to_str().ok()?;
    for part in raw.split(',') {
        let mut segments = part.split(';');
        let target = segments.next()?.trim();
        let is_next = segments.any(|s| s.trim() == "rel=\"next\"");
        if is_next
            && let Some(candidate) = target.strip_prefix('<').and_then(|s| s.strip_suffix('>'))
            && candidate.starts_with(base)
        {
            return Some(candidate.to_owned());
        }
    }
    None
}
