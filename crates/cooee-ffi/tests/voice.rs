//! Voice v2 FFI integration tests: `/speech`, `say` (`via: voice`), `file` download, VAD gate,
//! turn machine barge-in, streaming TTS sentence chunker, voice notes, and bird audio/haptics.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use crate::common::{client, serve};
use axum::Router;
use axum::body::Bytes;
use axum::http::header;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use cooee_ffi::voice::{
    BirdTouchKind, DictationAction, DictationHandle, HapticCue, SentenceChunker, SlideAction,
    SpeechPick, TurnCommand, TurnEngineHandle, TurnEvent, VadEdge, VoiceEngine, VoiceGateHandle,
    VoiceMeterHandle, bird_haptic_cue, default_turns, parse_voice_note, reconcile_speech_pick,
    synthesize_bird_sound, turns_wait_ms, voice_note_clock, voice_note_filename, voice_note_slide,
};
use cooee_proto::api::{Message, codec};
use cooee_proto::{BirdSpecies, Via};

const SPEECH: &str = r#"{
  "default": "fast",
  "pause": 900,
  "default_voice": "kokoro-af_heart",
  "models": [{"name": "fast", "label": "Fast", "megabytes": 626}],
  "voices": [
    {"id": "kokoro-af_heart", "engine": "kokoro", "label": "Heart", "language": "en", "megabytes": 82}
  ]
}"#;

async fn say_send(body: Bytes) -> impl IntoResponse {
    let m: Message = codec::decode(&body).unwrap();
    assert_eq!(m.via, Some(Via::Voice));
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], "null")
}

async fn say_queue(body: Bytes) -> impl IntoResponse {
    let m: Message = codec::decode(&body).unwrap();
    assert_eq!(m.via, Some(Via::Voice));
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], "[]")
}

async fn fake_voice_server() -> String {
    let app = Router::new()
        .route(
            "/api/v1/speech",
            get(|| async { ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], SPEECH) }),
        )
        .route("/api/v1/threads/t1/send", post(say_send))
        .route("/api/v1/threads/t1/queue", post(say_queue))
        .route(
            "/api/v1/threads/t1/files/voice-12s.m4a",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "audio/mp4")],
                    b"M4A_BYTES".as_slice(),
                )
            }),
        );
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn voice_client_fetches_speech_catalog_says_via_voice_and_downloads_audio_file() {
    let c = client(&fake_voice_server().await, Some("tok"));
    let catalog = c.speech_catalog().await.unwrap();
    assert_eq!(catalog.default_model, "fast");
    assert_eq!(catalog.pause_ms, Some(900));
    assert_eq!(catalog.voices.len(), 1);
    assert_eq!(catalog.voices[0].engine, VoiceEngine::Kokoro);

    let reconciled = reconcile_speech_pick(
        SpeechPick {
            name: Some("gone".into()),
            kept: None,
        },
        catalog,
    );
    assert!(reconciled.notice.unwrap().contains("no longer offered"));
    assert_eq!(reconciled.pick.kept.unwrap().name, "fast");

    c.say("t1".into(), "Why the drop?".into(), "r1".into(), false)
        .await
        .unwrap();
    c.say("t1".into(), "And Q4?".into(), "r2".into(), true)
        .await
        .unwrap();
    let audio = c.file("t1".into(), "voice-12s.m4a".into()).await.unwrap();
    assert_eq!(audio, b"M4A_BYTES");
    assert!(c.file("t1".into(), "../secret".into()).await.is_err());
}

#[test]
fn voice_ffi_handles_vad_barge_in_chunking_notes_and_bird_audio() {
    let turns = default_turns(Some(900));
    assert_eq!(turns_wait_ms(turns), 780);
    let gate = VoiceGateHandle::new(turns);
    for _ in 0..4 {
        assert_eq!(gate.feed(0.65, 32, false), None);
    }
    assert_eq!(gate.feed(0.65, 32, false), Some(VadEdge::Speech));
    assert!(gate.is_open());

    let meter = VoiceMeterHandle::new();
    assert_eq!(meter.take(0.4, 25), None);
    assert!(meter.take(0.4, 25).unwrap() > 0.8);

    let engine = TurnEngineHandle::new(780);
    assert_eq!(
        engine.reduce(TurnEvent::Reply { text: "Hi".into() }),
        [TurnCommand::Play { text: "Hi".into() }]
    );
    assert_eq!(
        engine.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    assert!(engine.snapshot().speaking && !engine.snapshot().playing);

    let chunker = SentenceChunker::new(vec!["en".into()], VoiceEngine::Kokoro, None);
    assert_eq!(chunker.push("First sentence".into()), Vec::new());
    let out = chunker.push(". Second ".into());
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].text, "First sentence.");
    assert_eq!(chunker.flush().unwrap().text, "Second");

    let fname = voice_note_filename(12);
    assert_eq!(parse_voice_note(fname).unwrap().seconds, 12);
    assert_eq!(voice_note_clock(74), "0:07,4");
    assert_eq!(voice_note_slide(-95.0, 0.0), SlideAction::Cancel);
    assert_eq!(voice_note_slide(0.0, -75.0), SlideAction::Lock);

    let chirp = synthesize_bird_sound(BirdSpecies::Galah, 0, BirdTouchKind::Poke).unwrap();
    assert_eq!(chirp.sample_rate, 44_100);
    assert!(chirp.samples.len() > 1_000);
    assert_eq!(bird_haptic_cue(BirdTouchKind::Poke), HapticCue::PokeAhap);
}

#[test]
fn dictation_handle_drives_voice_reducer_start_stop_and_send() {
    let dict = DictationHandle::new();
    assert_eq!(dict.toggle(), [DictationAction::Start]);
    assert!(dict.feed_rms(0.2) > 0.0);
    let snap = dict.hear("Hello".into(), "world".into());
    assert!(snap.active && snap.text == "Hello world");
    assert_eq!(
        dict.toggle(),
        [
            DictationAction::Stop,
            DictationAction::Send {
                text: "Hello world".into()
            }
        ]
    );
    assert_eq!(dict.toggle(), [DictationAction::Start]);
    assert_eq!(dict.cancel(), [DictationAction::Stop]);
    assert!(!dict.snapshot().active);
}

struct RecordingProgress(std::sync::Mutex<Vec<f64>>);

impl cooee_ffi::voice::SpeechDownloadListener for RecordingProgress {
    fn on_progress(&self, fraction: f64) {
        self.0.lock().unwrap().push(fraction);
    }
}

struct RecordingPcm(std::sync::Mutex<Vec<(Vec<f32>, u32)>>);

impl cooee_ffi::voice::PcmChunkListener for RecordingPcm {
    fn on_chunk(&self, samples: Vec<f32>, sample_rate: u32) {
        self.0.lock().unwrap().push((samples, sample_rate));
    }
}

fn speech_download_router() -> Router {
    let tree_json = r#"[
        {"type":"directory","path":"fast/AudioEncoder.mlmodelc"},
        {"type":"file","path":"fast/config.json","size":15},
        {"type":"file","path":"fast/AudioEncoder.mlmodelc/model.mil","size":12}
    ]"#;
    let tok_tree_json = r#"[
        {"type":"file","path":"tokenizer.json","size":12},
        {"type":"file","path":"tokenizer_config.json","size":17},
        {"type":"file","path":"config.json","size":22}
    ]"#;
    Router::new()
        .route(
            "/api/models/argmaxinc/whisperkit-coreml/tree/main/fast",
            get(move || async move { ([(header::CONTENT_TYPE, "application/json")], tree_json) }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/fast/config.json",
            get(|| async { b"{\"ok\":true}1234".as_slice() }),
        )
        .route(
            "/argmaxinc/whisperkit-coreml/resolve/main/fast/AudioEncoder.mlmodelc/model.mil",
            get(|| async { b"WEIGHT_BYTES".as_slice() }),
        )
        .route(
            "/api/models/openai/whisper-large-v3/tree/main",
            get(move || async move {
                ([(header::CONTENT_TYPE, "application/json")], tok_tree_json)
            }),
        )
        .route(
            "/openai/whisper-large-v3/resolve/main/tokenizer.json",
            get(|| async { b"{\"tok\":true}".as_slice() }),
        )
        .route(
            "/openai/whisper-large-v3/resolve/main/tokenizer_config.json",
            get(|| async { b"{\"cfg\":\"whisper\"}".as_slice() }),
        )
        .route(
            "/openai/whisper-large-v3/resolve/main/config.json",
            get(|| async { b"{\"model_type\":\"whisp\"}".as_slice() }),
        )
}

#[tokio::test(flavor = "multi_thread")]
async fn speech_store_downloads_variant_reports_progress_writes_marker_and_prunes() {
    use cooee_ffi::voice::{SpeechStoreHandle, SpeechVariant};
    use std::sync::Arc;

    let base = serve(speech_download_router()).await;

    let root = std::env::temp_dir().join(format!("cooee-ffi-speech-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let handle = SpeechStoreHandle::new(root.to_string_lossy().into_owned()).unwrap();

    let old = SpeechVariant {
        name: "old_model".into(),
        repo: "argmaxinc/whisperkit-coreml".into(),
        label: "Old".into(),
        megabytes: 500,
        note: None,
    };
    handle.mark_fetched(old.clone()).unwrap();
    assert!(handle.ready_folder(old.clone()).is_some());

    let fast = SpeechVariant {
        name: "fast".into(),
        repo: "argmaxinc/whisperkit-coreml".into(),
        label: "Fast".into(),
        megabytes: 626,
        note: None,
    };
    let progress = Arc::new(RecordingProgress(std::sync::Mutex::new(Vec::new())));
    let folder = handle
        .download_variant(fast.clone(), Some(base), Some(progress.clone()))
        .await
        .unwrap();

    assert_eq!(handle.ready_folder(fast.clone()), Some(folder.clone()));
    assert!(handle.ready_folder(old).is_none());
    let tok_dir =
        std::path::PathBuf::from(handle.tokenizer_folder()).join("models/openai/whisper-large-v3");
    assert_eq!(
        std::fs::read(tok_dir.join("tokenizer.json")).unwrap(),
        b"{\"tok\":true}"
    );
    assert_eq!(
        std::fs::read(tok_dir.join("tokenizer_config.json")).unwrap(),
        b"{\"cfg\":\"whisper\"}"
    );
    let seen = progress.0.lock().unwrap();
    assert!(seen.last().is_some_and(|v| (*v - 1.0).abs() < 1e-6));

    std::fs::remove_dir_all(&root).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn kokoro_client_streams_pcm_from_loopback_and_rejects_remote_hosts() {
    use cooee_ffi::voice::KokoroClient;
    use std::sync::Arc;

    assert!(KokoroClient::new("https://example.com/tts".into()).is_err());

    let mut pcm = Vec::new();
    for sample in [0_i16, 16_384, -16_384, i16::MAX] {
        pcm.extend_from_slice(&sample.to_le_bytes());
    }
    let pcm_bytes = Bytes::from(pcm);
    let app = Router::new().route(
        "/v1/audio/speech",
        post(move |body: Bytes| {
            let pcm_bytes = pcm_bytes.clone();
            async move {
                let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
                assert_eq!(json["input"], "Hello world");
                assert_eq!(json["voice"], "af_heart");
                assert_eq!(json["response_format"], "pcm");
                pcm_bytes
            }
        }),
    );
    let base = serve(app).await;
    let client = KokoroClient::new(format!("{base}/v1/audio/speech")).unwrap();
    let listener = Arc::new(RecordingPcm(std::sync::Mutex::new(Vec::new())));
    client
        .synthesize(
            "Hello world".into(),
            "af_heart".into(),
            "en".into(),
            listener.clone(),
        )
        .await
        .unwrap();

    let chunks = listener.0.lock().unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].1, 24_000);
    assert_eq!(chunks[0].0.len(), 4);
    assert!((chunks[0].0[0] - 0.0).abs() < 1e-4);
    assert!((chunks[0].0[3] - 1.0).abs() < 1e-4);
}
