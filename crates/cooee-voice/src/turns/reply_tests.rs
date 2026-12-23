use super::*;
use crate::spoken::VoiceEngine;

const NONE: [TurnCommand; 0] = [];

fn spoken_texts(commands: &[TurnCommand]) -> Vec<&str> {
    commands
        .iter()
        .filter_map(|cmd| match cmd {
            TurnCommand::Speak(line) => Some(line.text.as_str()),
            _ => None,
        })
        .collect()
}

fn finish_silence_pause(tm: &mut TurnMachine) {
    let _ = tm.reduce(TurnEvent::Silence);
    let generation = tm.snapshot().generation;
    let cmds = tm.reduce(TurnEvent::Elapsed(generation));
    assert_eq!(cmds, [TurnCommand::Take { use_whisper: false }]);
}

#[test]
fn overlapping_previous_reply_playback_does_not_suppress_new_reply_on_noise() {
    let mut tm = TurnMachine::new(300);

    let c1 = tm.reduce(TurnEvent::Delta("Do not proceed. ".into()));
    assert_eq!(spoken_texts(&c1), ["Do not proceed."]);
    assert!(tm.snapshot().playing);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Do not proceed.".into())),
        NONE
    );
    assert!(tm.snapshot().playing);

    assert_eq!(tm.reduce(TurnEvent::Delta("Do not ".into())), NONE);

    assert_eq!(
        tm.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    assert!(!tm.snapshot().playing);
    assert_eq!(tm.reduce(TurnEvent::Delta("delete. ".into())), NONE);

    finish_silence_pause(&mut tm);
    assert_eq!(tm.snapshot().pending_takes, 1);
    let resumed = tm.reduce(TurnEvent::TakeFinished { spoke_text: false });
    assert_eq!(spoken_texts(&resumed), ["Do not delete."]);
    assert!(tm.snapshot().playing);
    assert_eq!(tm.snapshot().pending_takes, 0);

    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Do not delete.".into())),
        NONE
    );
    assert!(tm.snapshot().playing);
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);
    assert!(!tm.snapshot().playing);
}

#[test]
fn previous_reply_draining_clears_playing_while_new_reply_is_only_buffering() {
    let mut tm = TurnMachine::new(300);
    let c1 = tm.reduce(TurnEvent::Delta("First reply. ".into()));
    assert_eq!(spoken_texts(&c1), ["First reply."]);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("First reply.".into())),
        NONE
    );
    assert!(tm.snapshot().playing);

    assert_eq!(tm.reduce(TurnEvent::Delta("Partial ".into())), NONE);
    assert!(tm.snapshot().playing);

    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);
    assert!(!tm.snapshot().playing);
}

#[test]
fn barge_in_suppresses_current_reply_that_already_streamed_even_between_sentences() {
    let mut tm = TurnMachine::new(300);

    let c1 = tm.reduce(TurnEvent::Delta("Sentence one. ".into()));
    assert_eq!(spoken_texts(&c1), ["Sentence one."]);
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);
    assert!(tm.snapshot().playing);

    assert_eq!(
        tm.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    finish_silence_pause(&mut tm);
    assert_eq!(
        tm.reduce(TurnEvent::TakeFinished { spoke_text: false }),
        NONE
    );
    assert_eq!(tm.reduce(TurnEvent::Delta("Sentence two. ".into())), NONE);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Sentence one. Sentence two.".into())),
        NONE
    );
    assert!(!tm.snapshot().playing);

    let fresh = tm.reduce(TurnEvent::Delta("Fresh answer. ".into()));
    assert_eq!(spoken_texts(&fresh), ["Fresh answer."]);
}

#[test]
fn real_speech_suppresses_buffered_deltas_and_deferred_reply_while_mute_resumes_them() {
    let mut tm = TurnMachine::new(300);
    tm.reduce(TurnEvent::ConfigureSpeech {
        languages: vec!["en".into()],
        engine: VoiceEngine::System,
        voice: None,
    });

    assert_eq!(tm.reduce(TurnEvent::Delta("Never ".into())), NONE);
    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(tm.reduce(TurnEvent::Delta("mind. ".into())), NONE);
    finish_silence_pause(&mut tm);
    assert_eq!(
        tm.reduce(TurnEvent::TakeFinished { spoke_text: true }),
        NONE
    );
    assert_eq!(tm.reduce(TurnEvent::Delta("Extra tail. ".into())), NONE);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Never mind. Extra tail.".into())),
        NONE
    );

    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(tm.reduce(TurnEvent::Delta("Do not ".into())), NONE);
    assert_eq!(
        tm.reduce(TurnEvent::Mute(true)),
        [TurnCommand::CancelPause, TurnCommand::Discard]
    );
    let emitted = tm.reduce(TurnEvent::Delta("cancel. ".into()));
    assert_eq!(spoken_texts(&emitted), ["Do not cancel."]);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Do not cancel.".into())),
        NONE
    );
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);
    assert_eq!(tm.reduce(TurnEvent::Mute(false)), NONE);

    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Deferred update.".into())),
        NONE
    );
    finish_silence_pause(&mut tm);
    let played = tm.reduce(TurnEvent::TakeFinished { spoke_text: false });
    assert_eq!(spoken_texts(&played), ["Deferred update."]);
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);

    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Superseded update.".into())),
        NONE
    );
    finish_silence_pause(&mut tm);
    assert_eq!(
        tm.reduce(TurnEvent::TakeFinished { spoke_text: true }),
        NONE
    );
}

#[test]
fn turn_idle_interrupted_and_segment_takes_arbitrate_cleanly() {
    let mut tm = TurnMachine::new(300);

    assert_eq!(tm.reduce(TurnEvent::Delta("Half a cancelled".into())), NONE);
    assert_eq!(tm.reduce(TurnEvent::TurnIdle), NONE);
    let next = tm.reduce(TurnEvent::Delta("Fresh answer. ".into()));
    assert_eq!(spoken_texts(&next), ["Fresh answer."]);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Fresh answer.".into())),
        NONE
    );
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);

    let part1 = tm.reduce(TurnEvent::Delta("Interrupted. ".into()));
    assert_eq!(spoken_texts(&part1), ["Interrupted."]);
    assert_eq!(
        tm.reduce(TurnEvent::Interrupted),
        [
            TurnCommand::CancelPause,
            TurnCommand::Discard,
            TurnCommand::Hush
        ]
    );
    assert!(!tm.snapshot().playing);
    assert_eq!(
        tm.reduce(TurnEvent::Delta("Still suppressed. ".into())),
        NONE
    );
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply(
            "Interrupted. Still suppressed.".into()
        )),
        NONE
    );
    let after = tm.reduce(TurnEvent::AgentReply("Back online.".into()));
    assert_eq!(spoken_texts(&after), ["Back online."]);
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);

    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(
        tm.reduce(TurnEvent::SegmentReady),
        [TurnCommand::TakeSegment { use_whisper: false }]
    );
    assert_eq!(tm.snapshot().pending_takes, 1);
    finish_silence_pause(&mut tm);
    assert_eq!(tm.snapshot().pending_takes, 2);
    assert_eq!(
        tm.reduce(TurnEvent::AgentReply("Wait for both takes.".into())),
        NONE
    );
    assert_eq!(
        tm.reduce(TurnEvent::TakeFinished { spoke_text: false }),
        NONE
    );
    assert_eq!(tm.snapshot().pending_takes, 1);
    let released = tm.reduce(TurnEvent::TakeFinished { spoke_text: false });
    assert_eq!(spoken_texts(&released), ["Wait for both takes."]);
    assert_eq!(tm.snapshot().pending_takes, 0);
}
