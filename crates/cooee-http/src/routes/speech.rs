//! `GET /api/v1/speech`: the `WhisperKit` STT models, streaming TTS/Kokoro voices, default picks, and silence pause.

use std::{fs, io, path::Path};

use axum::{Router, extract::State, response::IntoResponse};
use cooee_core::voice::SpeechCatalog;

use crate::{
    http::{AppState, Json, Result, plain},
    routing::get,
};

const BUILT_IN: &str = include_str!("../../speech.json");

fn served(config: Option<&Path>) -> Result<SpeechCatalog, String> {
    let file = config.map(|d| d.join("speech.json"));
    let why = match file.as_deref().map(fs::read_to_string) {
        None => None,
        Some(Err(e)) if e.kind() == io::ErrorKind::NotFound => None,
        Some(Err(e)) => Some(e.to_string()),
        Some(Ok(text)) => match SpeechCatalog::parse_checked(&text) {
            Ok(mut c) => {
                c.broken = None;
                return Ok(c);
            }
            Err(why) => Some(why),
        },
    };
    let mut catalog = SpeechCatalog::parse_checked(BUILT_IN)?;
    catalog.broken = why.map(|w| format!("speech.json: {w}; the built-in list is served"));
    Ok(catalog)
}

async fn speech(State(app): State<AppState>) -> Result<axum::response::Response> {
    let dir = app.data.1.clone();
    let res = tokio::task::spawn_blocking(move || served(dir.as_deref())).await?;
    match res {
        Ok(catalog) => Ok(Json(catalog).into_response()),
        Err(why) => plain(500, &why),
    }
}

pub(super) fn routes() -> Router<AppState> {
    Router::new().route("/speech", get(speech))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_core::voice::SpeechVariant;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("cooee-speech-{name}-{}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(c: &SpeechCatalog) -> Vec<&str> {
        c.models.iter().map(|v| v.name.as_str()).collect()
    }

    #[test]
    fn no_file_serves_the_built_in_list() {
        let dir = tmp("none");
        for c in [served(None).unwrap(), served(Some(&dir)).unwrap()] {
            assert_eq!(names(&c).len(), 2);
            assert_eq!(c.default, names(&c)[0]);
            assert_eq!((c.pause, c.broken), (Some(900), None));
            assert_eq!(c.voices.len(), 3);
            assert_eq!(c.default_voice.as_deref(), Some("kokoro-af_heart"));
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_variant_added_to_the_config_folders_file_is_served() {
        let dir = tmp("added");
        let mut c = SpeechCatalog::parse_checked(BUILT_IN).unwrap();
        c.models.push(SpeechVariant {
            name: "distil-whisper_distil-large-v3_turbo".into(),
            repo: Some("me/models".into()),
            label: "Distil".into(),
            megabytes: 600,
            note: None,
        });
        c.pause = Some(1200);
        fs::write(dir.join("speech.json"), serde_json::to_string(&c).unwrap()).unwrap();
        let wire = serde_json::to_value(served(Some(&dir)).unwrap()).unwrap();
        assert_eq!(
            wire["models"][2]["name"],
            "distil-whisper_distil-large-v3_turbo"
        );
        assert_eq!(wire["models"][2]["repo"], "me/models");
        assert_eq!(wire["pause"], 1200);
        assert!(wire["models"][0].get("repo").is_none() && wire.get("broken").is_none());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_broken_file_serves_the_built_in_list_with_why() {
        let dir = tmp("broken");
        let cases = [
            (
                r#"{"default":"a","models":[{"name":"../a","label":"A","megabytes":1}]}"#,
                "not a model name",
            ),
            (
                r#"{"default":"a","models":[{"name":"a","repo":"x/../y","label":"A","megabytes":1}]}"#,
                "not a model name",
            ),
            (
                r#"{"default":"b","models":[{"name":"a","label":"A","megabytes":1}]}"#,
                "default b",
            ),
            (
                r#"{"default":"a","models":[{"name":"a","label":"A","megabytes":1},{"name":"a","label":"B","megabytes":1}]}"#,
                "twice",
            ),
            (
                r#"{"default":"a","pause":20,"models":[{"name":"a","label":"A","megabytes":1}]}"#,
                "pause",
            ),
            ("{", "EOF"),
        ];
        for (text, why) in cases {
            fs::write(dir.join("speech.json"), text).unwrap();
            let c = served(Some(&dir)).unwrap();
            assert_eq!(
                names(&c),
                names(&SpeechCatalog::parse_checked(BUILT_IN).unwrap())
            );
            assert!(
                c.broken.as_deref().unwrap().contains(why),
                "{text}: {:?}",
                c.broken
            );
        }
        fs::remove_dir_all(&dir).ok();
    }
}
