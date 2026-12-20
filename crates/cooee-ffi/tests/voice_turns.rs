#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "integration tests assert directly on expected command sequences"
)]

use cooee_ffi::voice::{TurnCommand, TurnEngineHandle, TurnEvent, VoiceEngine};

const NONE: [TurnCommand; 0] = [];

#[test]
fn turn_engine_handle_arbitrates_streaming_replies_and_playback_ownership() {
    let engine = TurnEngineHandle::new(300);
    assert_eq!(
        engine.reduce(TurnEvent::ConfigureSpeech {
            languages: vec!["en".into()],
            engine: VoiceEngine::System,
            voice: None,
        }),
        NONE
    );
    let first = engine.reduce(TurnEvent::Delta {
        text: "First. ".into(),
    });
    assert!(matches!(first.as_slice(), [TurnCommand::Speak { line }] if line.text == "First."));
    assert_eq!(
        engine.reduce(TurnEvent::AgentReply {
            markdown: "First.".into()
        }),
        NONE
    );
    assert!(engine.snapshot().playing);

    // Next reply buffers an unspoken prefix while prior playback is still active; noise hushes prior reply only.
    assert_eq!(
        engine.reduce(TurnEvent::Delta {
            text: "Do not ".into()
        }),
        NONE
    );
    assert_eq!(
        engine.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    assert_eq!(
        engine.reduce(TurnEvent::Delta {
            text: "delete. ".into()
        }),
        NONE
    );
    let _ = engine.reduce(TurnEvent::Silence);
    let generation = engine.snapshot().generation;
    assert_eq!(
        engine.reduce(TurnEvent::Elapsed { generation }),
        [TurnCommand::Take { use_whisper: false }]
    );
    assert_eq!(engine.snapshot().pending_takes, 1);
    let resumed = engine.reduce(TurnEvent::TakeFinished { spoke_text: false });
    assert!(
        matches!(resumed.as_slice(), [TurnCommand::Speak { line }] if line.text == "Do not delete.")
    );
    assert_eq!(engine.snapshot().pending_takes, 0);
}
