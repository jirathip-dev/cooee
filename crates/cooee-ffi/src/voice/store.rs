//! `UniFFI` bridge for persistent `WhisperKit` model storage and Hugging Face downloads.
//!
//! All disk persistence (`pick.json`, `<root>/models/<owner>/<repo>/<variant>`, atomic `fetched`
//! markers, pruning) and HTTP model downloading live here in Rust per the Ardia architecture.

mod download;
mod tree;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cooee_voice::{self, SpeechStore};

use super::catalog::{ReconciledPick, SpeechCatalog, SpeechPick, SpeechVariant};
use crate::{FfiError, runtime};

/// Receives fractional download progress (`0.0..=1.0`) while fetching a `WhisperKit` variant.
#[uniffi::export(with_foreign)]
pub trait SpeechDownloadListener: Send + Sync {
    fn on_progress(&self, fraction: f64);
}

/// Persistent `WhisperKit` speech model store and Hugging Face downloader exposed to Swift.
#[derive(uniffi::Object)]
pub struct SpeechStoreHandle {
    store: Mutex<SpeechStore>,
    http: reqwest::Client,
}

#[uniffi::export]
impl SpeechStoreHandle {
    /// Creates a store rooted at `root`.
    #[uniffi::constructor]
    pub fn new(root: String) -> Result<Arc<Self>, FfiError> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::limited(10))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(120))
            .build()?;
        Ok(Arc::new(Self {
            store: Mutex::new(SpeechStore::new(PathBuf::from(root))),
            http,
        }))
    }

    #[must_use]
    pub fn root(&self) -> String {
        self.with_store(|s| s.root().to_string_lossy().into_owned())
    }

    #[must_use]
    pub fn tokenizer_folder(&self) -> String {
        self.with_store(|s| s.tokenizer_dir().to_string_lossy().into_owned())
    }

    #[must_use]
    pub fn current_pick(&self) -> SpeechPick {
        let pick = self.with_store(SpeechStore::load_pick);
        SpeechPick {
            name: pick.name,
            kept: pick.kept.map(Into::into),
        }
    }

    pub fn set_pick(&self, pick: SpeechPick) -> Result<(), FfiError> {
        let core_pick = cooee_voice::SpeechPick {
            name: pick.name,
            kept: pick.kept.map(Into::into),
        };
        self.with_store(|s| s.save_pick(&core_pick))
            .map_err(|why| FfiError::Local { why })
    }

    pub fn reconcile(&self, catalog: SpeechCatalog) -> Result<ReconciledPick, FfiError> {
        let core_catalog: cooee_voice::SpeechCatalog = catalog.into();
        let (pick, notice) = self
            .with_store(|s| s.reconcile(&core_catalog))
            .map_err(|why| FfiError::Local { why })?;
        Ok(ReconciledPick {
            pick: SpeechPick {
                name: pick.name,
                kept: pick.kept.map(Into::into),
            },
            notice,
        })
    }

    pub fn folder(&self, variant: SpeechVariant) -> Result<String, FfiError> {
        let core_variant: cooee_voice::SpeechVariant = variant.into();
        let dir = self
            .with_store(|s| s.model_dir(&core_variant))
            .map_err(|why| FfiError::Local { why })?;
        Ok(dir.to_string_lossy().into_owned())
    }

    #[must_use]
    pub fn ready_folder(&self, variant: SpeechVariant) -> Option<String> {
        let core_variant: cooee_voice::SpeechVariant = variant.into();
        self.with_store(|s| s.ready_dir(&core_variant))
            .map(|p| p.to_string_lossy().into_owned())
    }

    pub fn mark_fetched(&self, variant: SpeechVariant) -> Result<String, FfiError> {
        let core_variant: cooee_voice::SpeechVariant = variant.into();
        let dir = self
            .with_store(|s| s.mark_fetched(&core_variant))
            .map_err(|why| FfiError::Local { why })?;
        Ok(dir.to_string_lossy().into_owned())
    }

    pub fn remove(&self, variant: SpeechVariant) -> Result<(), FfiError> {
        let core_variant: cooee_voice::SpeechVariant = variant.into();
        self.with_store(|s| s.remove(&core_variant))
            .map_err(|why| FfiError::Local { why })
    }

    pub fn prune_others(&self, keep: SpeechVariant) -> Result<(), FfiError> {
        let core_variant: cooee_voice::SpeechVariant = keep.into();
        self.with_store(|s| s.prune_others(&core_variant))
            .map_err(|why| FfiError::Local { why })
    }

    /// Downloads all files for `variant` from Hugging Face (or `endpoint` override in tests),
    /// writes the atomic `fetched` marker, prunes replaced variants, and returns the model folder.
    pub async fn download_variant(
        &self,
        variant: SpeechVariant,
        endpoint: Option<String>,
        listener: Option<Arc<dyn SpeechDownloadListener>>,
    ) -> Result<String, FfiError> {
        let core_variant: cooee_voice::SpeechVariant = variant.into();
        let store = self.with_store(Clone::clone);
        let http = self.http.clone();
        let base = download::parse_endpoint(endpoint.as_deref())?;
        runtime::run(async move {
            let dir =
                download::download_all(&http, &store, &core_variant, &base, listener.as_deref())
                    .await?;
            Ok(dir.to_string_lossy().into_owned())
        })
        .await
    }
}

impl SpeechStoreHandle {
    fn with_store<R>(&self, f: impl FnOnce(&SpeechStore) -> R) -> R {
        let guard = self.store.lock().unwrap_or_else(PoisonError::into_inner);
        f(&guard)
    }
}
