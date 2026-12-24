use super::*;

const NONE: [TurnCommand; 0] = [];

fn spoken(commands: &[TurnCommand]) -> Vec<&str> {
    commands
        .iter()
        .filter_map(|cmd| match cmd {
            TurnCommand::Speak(line) => Some(line.text.as_str()),
            _ => None,
        })
        .collect()
}

fn delta(tm: &mut TurnMachine, text: &str) -> Vec<TurnCommand> {
    tm.reduce(TurnEvent::Delta(text.into()))
}

fn take(tm: &mut TurnMachine) {
    let _ = tm.reduce(TurnEvent::Silence);
    let generation = tm.snapshot().generation;
    assert_eq!(
        tm.reduce(TurnEvent::Elapsed(generation)),
        [TurnCommand::Take { use_whisper: false }]
    );
}

fn asked() -> TurnMachine {
    let mut tm = TurnMachine::new(300);
    assert_eq!(
        spoken(&delta(&mut tm, "I need approval. ")),
        ["I need approval."]
    );
    assert_eq!(tm.reduce(TurnEvent::TurnBlocked(true)), NONE);
    tm
}

fn drained() -> TurnMachine {
    let mut tm = asked();
    assert_eq!(tm.reduce(TurnEvent::PlaybackDrained), NONE);
    assert!(!tm.snapshot().playing);
    tm
}

#[test]
fn approval_wait_releases_playback_once_the_audio_drains() {
    let mut tm = asked();
    assert!(tm.snapshot().playing);
    tm.reduce(TurnEvent::PlaybackDrained);
    assert!(!tm.snapshot().playing);

    let mut tm = TurnMachine::new(300);
    delta(&mut tm, "I need approval. ");
    tm.reduce(TurnEvent::PlaybackDrained);
    assert!(tm.snapshot().playing);
    tm.reduce(TurnEvent::TurnBlocked(true));
    assert!(!tm.snapshot().playing);
}

#[test]
fn speech_or_noise_during_an_approval_wait_keeps_the_rest_of_the_reply() {
    for spoke_text in [true, false] {
        let mut tm = drained();
        assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
        take(&mut tm);
        assert_eq!(tm.reduce(TurnEvent::TakeFinished { spoke_text }), NONE);
        tm.reduce(TurnEvent::TurnBlocked(false));
        let rest = delta(&mut tm, "Done, deleted three files. ");
        assert_eq!(spoken(&rest), ["Done, deleted three files."]);
        assert_eq!(
            tm.reduce(TurnEvent::AgentReply(
                "I need approval. Done, deleted three files.".into()
            )),
            NONE
        );
    }
}

#[test]
fn speech_over_the_request_hushes_it_and_keeps_the_unspoken_buffer() {
    let mut tm = asked();
    assert_eq!(delta(&mut tm, "Do not "), NONE);
    assert_eq!(
        tm.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    take(&mut tm);
    tm.reduce(TurnEvent::TakeFinished { spoke_text: true });
    tm.reduce(TurnEvent::TurnBlocked(false));
    assert_eq!(spoken(&delta(&mut tm, "delete. ")), ["Do not delete."]);
}

#[test]
fn an_answer_still_being_heard_when_the_turn_resumes_does_not_drop_the_outcome() {
    let mut tm = drained();
    tm.reduce(TurnEvent::Speech);
    tm.reduce(TurnEvent::TurnBlocked(false));
    assert_eq!(delta(&mut tm, "Done. "), NONE);
    take(&mut tm);
    let heard = tm.reduce(TurnEvent::TakeFinished { spoke_text: true });
    assert_eq!(spoken(&heard), ["Done."]);

    let mut tm = drained();
    tm.reduce(TurnEvent::Speech);
    take(&mut tm);
    tm.reduce(TurnEvent::TurnBlocked(false));
    assert_eq!(delta(&mut tm, "Done. Three "), NONE);
    assert_eq!(delta(&mut tm, "files."), NONE);
    let full = "I need approval. Done. Three files.";
    assert_eq!(tm.reduce(TurnEvent::AgentReply(full.into())), NONE);
    assert_eq!(tm.reduce(TurnEvent::TurnIdle), NONE);
    let heard = tm.reduce(TurnEvent::TakeFinished { spoke_text: true });
    assert_eq!(spoken(&heard), ["Done.", "Three files."]);
}

#[test]
fn barge_in_after_the_wait_still_suppresses_the_reply() {
    let mut tm = drained();
    tm.reduce(TurnEvent::TurnBlocked(false));
    assert_eq!(spoken(&delta(&mut tm, "Done. ")), ["Done."]);
    assert_eq!(
        tm.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    assert_eq!(delta(&mut tm, "Deleted three files. "), NONE);

    let mut tm = drained();
    tm.reduce(TurnEvent::Speech);
    take(&mut tm);
    tm.reduce(TurnEvent::TurnBlocked(false));
    tm.reduce(TurnEvent::TakeFinished { spoke_text: true });
    tm.reduce(TurnEvent::Speech);
    assert_eq!(delta(&mut tm, "Done. "), NONE);
    take(&mut tm);
    assert_eq!(
        tm.reduce(TurnEvent::TakeFinished { spoke_text: true }),
        NONE
    );
    assert_eq!(delta(&mut tm, "Deleted three files. "), NONE);
}

#[test]
fn a_barge_in_before_the_request_does_not_silence_the_outcome() {
    let mut tm = TurnMachine::new(300);
    delta(&mut tm, "Looking. ");
    tm.reduce(TurnEvent::Speech);
    take(&mut tm);
    tm.reduce(TurnEvent::TakeFinished { spoke_text: true });
    assert_eq!(delta(&mut tm, "I need approval. "), NONE);
    tm.reduce(TurnEvent::TurnBlocked(true));
    tm.reduce(TurnEvent::TurnBlocked(false));
    assert_eq!(spoken(&delta(&mut tm, "Done. ")), ["Done."]);
}

#[test]
fn failures_and_interruptions_during_the_wait_keep_the_outcome_and_a_cancelled_wait_drops_it() {
    for event in [
        TurnEvent::Failed("recognizer busy".into()),
        TurnEvent::Interrupted,
    ] {
        let mut tm = drained();
        tm.reduce(TurnEvent::Speech);
        take(&mut tm);
        tm.reduce(event);
        tm.reduce(TurnEvent::TurnBlocked(false));
        assert_eq!(spoken(&delta(&mut tm, "Done. ")), ["Done."]);
    }

    let mut tm = asked();
    delta(&mut tm, "Do not ");
    tm.reduce(TurnEvent::TurnIdle);
    assert_eq!(spoken(&delta(&mut tm, "All clear. ")), ["All clear."]);
    tm.reduce(TurnEvent::PlaybackDrained);
    assert!(tm.snapshot().playing);
}
