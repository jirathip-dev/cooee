//! Whisper tokenizer repo resolution and local presence checks for offline `WhisperKit` inference.

use std::fs;
use std::path::Path;

use serde::Deserialize;

/// Required files inside a local Hugging Face Whisper tokenizer folder.
pub const REQUIRED_TOKENIZER_FILES: [&str; 2] = ["tokenizer.json", "tokenizer_config.json"];

/// Optional metadata file also read by `LanguageModelConfigurationFromHub` when present.
pub const OPTIONAL_TOKENIZER_FILES: [&str; 1] = ["config.json"];

#[derive(Debug, Deserialize)]
struct WhisperConfig {
    #[serde(default)]
    vocab_size: Option<u32>,
    #[serde(default)]
    d_model: Option<u32>,
}

/// Returns `true` when `dir` contains non-empty `tokenizer.json` and `tokenizer_config.json`.
#[must_use]
pub fn has_local_tokenizer_files(dir: &Path) -> bool {
    REQUIRED_TOKENIZER_FILES
        .iter()
        .all(|name| fs::metadata(dir.join(name)).is_ok_and(|meta| meta.is_file() && meta.len() > 0))
}

/// Resolves the `OpenAI` Hugging Face tokenizer repository (`openai/whisper-*`) for a downloaded
/// `WhisperKit` variant using `config.json` dimensions first (matching `WhisperKit`'s
/// `ModelUtilities.detectVariant`) and falling back to the variant folder name.
#[must_use]
pub fn infer_tokenizer_repo(variant_name: &str, model_dir: &Path) -> &'static str {
    if let Some(repo) = infer_from_config(&model_dir.join("config.json")) {
        return repo;
    }
    infer_from_variant_name(variant_name)
}

fn infer_from_config(config_path: &Path) -> Option<&'static str> {
    let bytes = fs::read(config_path).ok()?;
    let cfg: WhisperConfig = serde_json::from_slice(&bytes).ok()?;
    match (cfg.vocab_size?, cfg.d_model) {
        (51_866, _) => Some("openai/whisper-large-v3"),
        (51_865, Some(384)) => Some("openai/whisper-tiny"),
        (51_865, Some(512)) => Some("openai/whisper-base"),
        (51_865, Some(768)) => Some("openai/whisper-small"),
        (51_865, Some(1024)) => Some("openai/whisper-medium"),
        (51_865, Some(1280)) => Some("openai/whisper-large-v2"),
        (51_864, Some(384)) => Some("openai/whisper-tiny.en"),
        (51_864, Some(512)) => Some("openai/whisper-base.en"),
        (51_864, Some(768)) => Some("openai/whisper-small.en"),
        (51_864, Some(1024)) => Some("openai/whisper-medium.en"),
        _ => None,
    }
}

fn infer_from_variant_name(variant_name: &str) -> &'static str {
    let lower = variant_name.to_ascii_lowercase();
    if lower.contains("large-v3") || lower.contains("large_v3") || lower.contains("v3") {
        "openai/whisper-large-v3"
    } else if lower.contains("large-v2") || lower.contains("large_v2") {
        "openai/whisper-large-v2"
    } else if lower.contains("large") {
        "openai/whisper-large"
    } else if lower.contains("medium.en") || lower.contains("medium_en") {
        "openai/whisper-medium.en"
    } else if lower.contains("medium") {
        "openai/whisper-medium"
    } else if lower.contains("small.en") || lower.contains("small_en") {
        "openai/whisper-small.en"
    } else if lower.contains("small") {
        "openai/whisper-small"
    } else if lower.contains("base.en") || lower.contains("base_en") {
        "openai/whisper-base.en"
    } else if lower.contains("base") {
        "openai/whisper-base"
    } else if lower.contains("tiny.en") || lower.contains("tiny_en") {
        "openai/whisper-tiny.en"
    } else if lower.contains("tiny") {
        "openai/whisper-tiny"
    } else {
        "openai/whisper-large-v3"
    }
}
