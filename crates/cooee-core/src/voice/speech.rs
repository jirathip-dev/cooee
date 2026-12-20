//! Speech catalog and pick types shared by `GET /api/v1/speech`, `cooee-ffi`, and Apple Settings
//! (port of legacy `Speech.swift` and `routes/speech.rs` validation, extended with TTS voices).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::spoken::VoiceEngine;

/// Default Hugging Face repository for `WhisperKit` Core ML models.
pub const DEFAULT_SPEECH_REPO: &str = "argmaxinc/whisperkit-coreml";

/// One `WhisperKit` model variant offered by the server, fetched by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechVariant {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub label: String,
    pub megabytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl SpeechVariant {
    /// Effective Hugging Face repository (`repo` or [`DEFAULT_SPEECH_REPO`]).
    #[must_use]
    pub fn effective_repo(&self) -> &str {
        self.repo.as_deref().unwrap_or(DEFAULT_SPEECH_REPO)
    }
}

/// One TTS voice offered by the server (e.g. Kokoro on-device neural voices or Apple system voice).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsVoice {
    pub id: String,
    pub engine: VoiceEngine,
    pub label: String,
    pub language: String,
    #[serde(default)]
    pub megabytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `GET /api/v1/speech`: available STT models, optional TTS voices, default picks, and silence pause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechCatalog {
    pub default: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<u64>,
    pub models: Vec<SpeechVariant>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voices: Vec<TtsVoice>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_voice: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broken: Option<String>,
}

impl SpeechCatalog {
    /// Validates and parses `text` as a [`SpeechCatalog`].
    pub fn parse_checked(text: &str) -> Result<Self, String> {
        let catalog: Self = serde_json::from_str(text).map_err(|e| e.to_string())?;
        catalog.validate()?;
        Ok(catalog)
    }

    /// Validates safe folder names, unique entries, valid default references, and bounded pause.
    pub fn validate(&self) -> Result<(), String> {
        let mut names = HashSet::new();
        for v in &self.models {
            let repo_parts = v.repo.as_deref().map(|r| r.split('/').collect::<Vec<_>>());
            if !safe_folder(&v.name)
                || repo_parts.is_some_and(|r| r.len() != 2 || !r.iter().all(|p| safe_folder(p)))
            {
                return Err(format!("{:?} is not a model name and repo", v.name));
            }
            if !names.insert(v.name.as_str()) {
                return Err(format!("{} is listed twice", v.name));
            }
        }
        if !names.contains(self.default.as_str()) {
            return Err(format!("the default {} is not in models", self.default));
        }
        if self.pause.is_some_and(|p| !(200..=5000).contains(&p)) {
            return Err("pause is between 200 and 5000 ms".to_owned());
        }
        let mut voice_ids = HashSet::new();
        for voice in &self.voices {
            if !safe_folder(&voice.id) {
                return Err(format!("{:?} is not a voice id", voice.id));
            }
            if !voice_ids.insert(voice.id.as_str()) {
                return Err(format!("voice {} is listed twice", voice.id));
            }
        }
        if let Some(dv) = self.default_voice.as_deref()
            && !voice_ids.contains(dv)
        {
            return Err(format!("the default voice {dv} is not in voices"));
        }
        Ok(())
    }

    /// Resolves `name`, falling back to `default`.
    #[must_use]
    pub fn variant(&self, name: Option<&str>) -> Option<&SpeechVariant> {
        name.and_then(|n| self.models.iter().find(|v| v.name == n))
            .or_else(|| self.models.iter().find(|v| v.name == self.default))
    }

    /// Resolves a TTS voice by `id`, falling back to `default_voice` or the first entry.
    #[must_use]
    pub fn voice(&self, id: Option<&str>) -> Option<&TtsVoice> {
        id.and_then(|n| self.voices.iter().find(|v| v.id == n))
            .or_else(|| {
                self.default_voice
                    .as_deref()
                    .and_then(|d| self.voices.iter().find(|v| v.id == d))
            })
            .or_else(|| self.voices.first())
    }
}

/// The device's chosen speech variant and last resolved metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeechPick {
    pub name: Option<String>,
    pub kept: Option<SpeechVariant>,
}

impl SpeechPick {
    /// Reconciles the local pick against `catalog`, returning a notice when the picked variant disappeared.
    pub fn reconcile(&mut self, catalog: &SpeechCatalog) -> Option<String> {
        let gone = self
            .name
            .as_deref()
            .is_some_and(|n| !catalog.models.iter().any(|v| v.name == n));
        let was = self
            .kept
            .as_ref()
            .map(|k| k.label.clone())
            .or_else(|| self.name.clone());
        if gone {
            self.name = None;
        }
        if let Some(resolved) = catalog.variant(self.name.as_deref()) {
            self.kept = Some(resolved.clone());
        }
        if !gone {
            return None;
        }
        let was = was?;
        let next = self
            .kept
            .as_ref()
            .map_or("Apple's speech", |k| k.label.as_str());
        Some(format!("{was} is no longer offered: {next}"))
    }
}

pub(crate) fn safe_folder(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && !part.contains("..")
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_validates_variants_voices_and_reconciles_removed_pick() {
        let raw = r#"{
            "default": "fast",
            "pause": 900,
            "default_voice": "kokoro-af_heart",
            "models": [
                {"name": "fast", "label": "Fast", "megabytes": 626},
                {"name": "best", "repo": "org/repo", "label": "Best", "megabytes": 947}
            ],
            "voices": [
                {"id": "kokoro-af_heart", "engine": "kokoro", "label": "Heart", "language": "en", "megabytes": 82},
                {"id": "system", "engine": "system", "label": "System", "language": "auto", "megabytes": 0}
            ]
        }"#;
        let catalog = SpeechCatalog::parse_checked(raw).unwrap();
        assert_eq!(
            catalog.variant(None).unwrap().effective_repo(),
            DEFAULT_SPEECH_REPO
        );
        assert_eq!(
            catalog.variant(Some("best")).unwrap().effective_repo(),
            "org/repo"
        );
        assert_eq!(catalog.voice(None).unwrap().engine, VoiceEngine::Kokoro);

        let mut pick = SpeechPick {
            name: Some("retired".into()),
            kept: Some(SpeechVariant {
                name: "retired".into(),
                repo: None,
                label: "Retired".into(),
                megabytes: 500,
                note: None,
            }),
        };
        let notice = pick.reconcile(&catalog).unwrap();
        assert_eq!(notice, "Retired is no longer offered: Fast");
        assert_eq!(pick.name, None);
        assert_eq!(pick.kept.as_ref().unwrap().name, "fast");
    }

    #[test]
    fn catalog_rejects_traversal_duplicates_and_bad_pause() {
        let cases = [
            r#"{"default":".","models":[{"name":".","label":"Dot","megabytes":1}]}"#,
            r#"{"default":"a","models":[{"name":"a","repo":"./repo","label":"A","megabytes":1}]}"#,
            r#"{"default":"a","models":[{"name":"a","repo":"org/.","label":"A","megabytes":1}]}"#,
            r#"{"default":"a","models":[{"name":"a","label":"A","megabytes":1}],"voices":[{"id":".","engine":"system","label":"Dot","language":"en"}]}"#,
            r#"{"default":"a","models":[{"name":"../a","label":"A","megabytes":1}]}"#,
            r#"{"default":"a","models":[{"name":"a","repo":"x/../y","label":"A","megabytes":1}]}"#,
            r#"{"default":"b","models":[{"name":"a","label":"A","megabytes":1}]}"#,
            r#"{"default":"a","models":[{"name":"a","label":"A","megabytes":1},{"name":"a","label":"B","megabytes":1}]}"#,
            r#"{"default":"a","pause":20,"models":[{"name":"a","label":"A","megabytes":1}]}"#,
            r#"{"default":"a","default_voice":"missing","models":[{"name":"a","label":"A","megabytes":1}]}"#,
        ];
        for text in cases {
            assert!(SpeechCatalog::parse_checked(text).is_err(), "{text}");
        }
    }
}
