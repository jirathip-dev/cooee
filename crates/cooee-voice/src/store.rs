//! Persistent on-disk store for `WhisperKit` speech models and the device's `SpeechPick`.
//!
//! Layout under `root`:
//! - `<root>/pick.json` — persisted [`SpeechPick`] (chosen variant name and last resolved metadata)
//! - `<root>/models/<owner>/<repo>/<variant>/` — downloaded model files
//! - `<root>/models/<owner>/<repo>/<variant>/fetched` — atomic JSON marker written once all files complete
//! - `<root>/tokenizers/` — tokenizer cache directory shared across variants

mod tokenizer;

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

pub use tokenizer::{OPTIONAL_TOKENIZER_FILES, REQUIRED_TOKENIZER_FILES};

use super::speech::{SpeechCatalog, SpeechPick, SpeechVariant, safe_folder};

const PICK_FILE: &str = "pick.json";
const MARKER_FILE: &str = "fetched";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct FetchedMarker {
    name: String,
    repo: String,
    fetched_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tokenizer_repo: Option<String>,
}

/// Manages local `WhisperKit` model folders, atomic `fetched` markers, and persisted `SpeechPick`.
#[derive(Debug, Clone)]
pub struct SpeechStore {
    root: PathBuf,
}

impl SpeechStore {
    /// Creates a store rooted at `root`.
    #[must_use]
    pub const fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Root directory of this store.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Tokenizer cache directory under this store's root.
    #[must_use]
    pub fn tokenizer_dir(&self) -> PathBuf {
        self.root.join("tokenizers")
    }

    /// Validates a Hugging Face `owner/repo` pair, returning `(owner, repo)`.
    fn validate_repo(repo: &str) -> Result<(&str, &str), String> {
        let mut parts = repo.split('/');
        let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("{repo:?} is not a valid Hugging Face repo"));
        };
        if !safe_folder(owner) || !safe_folder(name) {
            return Err(format!("{repo:?} is not a safe Hugging Face repo"));
        }
        Ok((owner, name))
    }

    /// Validates `variant`'s folder name and Hugging Face `owner/repo`, returning `(owner, repo, name)`.
    pub fn validate_variant(variant: &SpeechVariant) -> Result<(&str, &str, &str), String> {
        if !safe_folder(&variant.name) {
            return Err(format!("{:?} is not a safe model name", variant.name));
        }
        let (owner, name) = Self::validate_repo(variant.effective_repo())?;
        Ok((owner, name, &variant.name))
    }

    /// Canonical folder path on disk for `variant`: `<root>/models/<owner>/<repo>/<name>`.
    pub fn model_dir(&self, variant: &SpeechVariant) -> Result<PathBuf, String> {
        let (owner, repo, name) = Self::validate_variant(variant)?;
        Ok(self.root.join("models").join(owner).join(repo).join(name))
    }

    /// Canonical local folder for a Hugging Face tokenizer repo matching `WhisperKit`'s
    /// `HubApi` layout: `<root>/tokenizers/models/<owner>/<repo>`.
    pub fn tokenizer_repo_dir(&self, tokenizer_repo: &str) -> Result<PathBuf, String> {
        let (owner, repo) = Self::validate_repo(tokenizer_repo)?;
        Ok(self.tokenizer_dir().join("models").join(owner).join(repo))
    }

    /// Resolves a relative file path inside `variant`'s model folder, rejecting traversal or marker overwrites.
    pub fn resolve_model_file(
        &self,
        variant: &SpeechVariant,
        relative_path: &str,
    ) -> Result<PathBuf, String> {
        let base = self.model_dir(variant)?;
        resolve_safe_relative(&base, relative_path, Some(MARKER_FILE))
    }

    /// Resolves a relative file path inside `tokenizer_repo`'s local cache folder.
    pub fn resolve_tokenizer_file(
        &self,
        tokenizer_repo: &str,
        relative_path: &str,
    ) -> Result<PathBuf, String> {
        let base = self.tokenizer_repo_dir(tokenizer_repo)?;
        resolve_safe_relative(&base, relative_path, None)
    }

    /// Returns `true` when `dir` already contains non-empty local tokenizer files.
    #[must_use]
    pub fn has_local_tokenizer_files(dir: &Path) -> bool {
        tokenizer::has_local_tokenizer_files(dir)
    }

    /// Infers the Hugging Face Whisper tokenizer repo (`openai/whisper-*`) for a variant folder.
    #[must_use]
    pub fn infer_tokenizer_repo(variant_name: &str, model_dir: &Path) -> &'static str {
        tokenizer::infer_tokenizer_repo(variant_name, model_dir)
    }

    /// Loads the persisted [`SpeechPick`], returning default if none exists yet.
    #[must_use]
    pub fn load_pick(&self) -> SpeechPick {
        let path = self.root.join(PICK_FILE);
        fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Persists `pick` atomically under `<root>/pick.json`.
    pub fn save_pick(&self, pick: &SpeechPick) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(pick).map_err(|e| e.to_string())?;
        write_atomic(&self.root.join(PICK_FILE), &bytes)
    }

    /// Loads the persisted pick, reconciles it against `catalog`, persists the result, and returns `(pick, notice)`.
    pub fn reconcile(
        &self,
        catalog: &SpeechCatalog,
    ) -> Result<(SpeechPick, Option<String>), String> {
        let mut pick = self.load_pick();
        let notice = pick.reconcile(catalog);
        self.save_pick(&pick)?;
        Ok((pick, notice))
    }

    /// Returns `variant`'s folder if a valid `fetched` marker matching `variant` (and any recorded
    /// offline tokenizer files) exists on disk.
    #[must_use]
    pub fn ready_dir(&self, variant: &SpeechVariant) -> Option<PathBuf> {
        let dir = self.model_dir(variant).ok()?;
        let bytes = fs::read(dir.join(MARKER_FILE)).ok()?;
        let marker: FetchedMarker = serde_json::from_slice(&bytes).ok()?;
        if marker.name != variant.name || marker.repo != variant.effective_repo() {
            return None;
        }
        if let Some(ref tok_repo) = marker.tokenizer_repo {
            let tok_dir = self.tokenizer_repo_dir(tok_repo).ok()?;
            if !Self::has_local_tokenizer_files(&tok_dir) {
                return None;
            }
        }
        Some(dir)
    }

    /// Creates `variant`'s folder and atomically writes its `fetched` JSON marker.
    pub fn mark_fetched(&self, variant: &SpeechVariant) -> Result<PathBuf, String> {
        self.mark_fetched_with_tokenizer(variant, None)
    }

    /// Creates `variant`'s folder and atomically writes its `fetched` JSON marker with an optional
    /// external tokenizer repo reference verified on subsequent `ready_dir` checks.
    pub fn mark_fetched_with_tokenizer(
        &self,
        variant: &SpeechVariant,
        tokenizer_repo: Option<&str>,
    ) -> Result<PathBuf, String> {
        let dir = self.model_dir(variant)?;
        if let Some(repo) = tokenizer_repo {
            Self::validate_repo(repo)?;
        }
        let marker = FetchedMarker {
            name: variant.name.clone(),
            repo: variant.effective_repo().to_owned(),
            fetched_at_ms: now_ms(),
            tokenizer_repo: tokenizer_repo.map(str::to_owned),
        };
        let bytes = serde_json::to_vec(&marker).map_err(|e| e.to_string())?;
        write_atomic(&dir.join(MARKER_FILE), &bytes)?;
        Ok(dir)
    }

    /// Deletes `variant`'s model folder if present.
    pub fn remove(&self, variant: &SpeechVariant) -> Result<(), String> {
        let dir = self.model_dir(variant)?;
        if dir.exists() {
            fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Removes all downloaded variant folders other than `keep` so only one model occupies disk.
    pub fn prune_others(&self, keep: &SpeechVariant) -> Result<(), String> {
        let keep_dir = self.model_dir(keep)?;
        let models_root = self.root.join("models");
        if !models_root.exists() {
            return Ok(());
        }
        for owner in subdirs(&models_root)? {
            for repo in subdirs(&owner)? {
                for variant_dir in subdirs(&repo)? {
                    if variant_dir != keep_dir {
                        fs::remove_dir_all(&variant_dir).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        Ok(())
    }
}

fn resolve_safe_relative(
    base: &Path,
    relative_path: &str,
    forbidden: Option<&str>,
) -> Result<PathBuf, String> {
    let rel = Path::new(relative_path);
    if relative_path.is_empty()
        || relative_path.contains('\\')
        || rel.is_absolute()
        || forbidden.is_some_and(|name| relative_path == name)
    {
        return Err(format!("unsafe model file path {relative_path:?}"));
    }
    let mut clean = PathBuf::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir
            | Component::ParentDir
            | Component::RootDir
            | Component::Prefix(_) => {
                return Err(format!("unsafe model file path {relative_path:?}"));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(format!("empty model file path {relative_path:?}"));
    }
    Ok(base.join(clean))
}

fn subdirs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            out.push(entry.path());
        }
    }
    Ok(out)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn now_ms() -> u64 {
    let millis = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    u64::try_from(millis).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests;
