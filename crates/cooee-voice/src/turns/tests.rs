use super::*;

#[test]
fn voice_gate_requires_higher_confidence_and_longer_hold_to_barge_in() {
    let turns = Turns::default();
    assert_eq!(turns.wait_ms(), 780);
    let mut gate = VoiceGate::new(turns);
    // Idle onset: 5 * 32ms = 160ms at p=0.6 opens.
    for _ in 0..4 {
        assert_eq!(gate.feed(0.6, 32, false), None);
    }
    assert_eq!(gate.feed(0.6, 32, false), Some(VadEdge::Speech));
    assert!(gate.is_open());
    // Silence trail: 4 * 32ms = 128ms >= 120ms closes.
    for _ in 0..3 {
        assert_eq!(gate.feed(0.2, 32, false), None);
    }
    assert_eq!(gate.feed(0.2, 32, false), Some(VadEdge::Silence));
    assert!(!gate.is_open());

    // While playing: p=0.7 never trips barge-in.
    for _ in 0..20 {
        assert_eq!(gate.feed(0.7, 32, true), None);
    }
    // p=0.85 needs 240ms (8 * 32ms = 256ms).
    for _ in 0..7 {
        assert_eq!(gate.feed(0.85, 32, true), None);
    }
    assert_eq!(gate.feed(0.85, 32, true), Some(VadEdge::Speech));
}

#[test]
fn turn_machine_ignores_short_pause_and_stale_timers_and_handles_barge_in() {
    let mut tm = TurnMachine::new(480);
    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(
        tm.reduce(TurnEvent::Silence),
        [TurnCommand::SchedulePause {
            delay_ms: 480,
            generation: 1
        }]
    );
    // User resumes before pause elapses: generation increments to 2.
    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(
        tm.reduce(TurnEvent::Silence),
        [TurnCommand::SchedulePause {
            delay_ms: 480,
            generation: 2
        }]
    );
    // Stale timer from generation 1 does nothing.
    assert_eq!(tm.reduce(TurnEvent::Elapsed(1)), []);
    assert!(tm.snapshot().waiting);
    assert_eq!(
        tm.reduce(TurnEvent::Elapsed(2)),
        [TurnCommand::Take { use_whisper: false }]
    );
    assert!(!tm.snapshot().speaking);

    // Agent replies, user barges in -> hush, late reply dropped, Whisper used once ready.
    assert_eq!(
        tm.reduce(TurnEvent::Reply("Hello".into())),
        [TurnCommand::Play("Hello".into())]
    );
    assert_eq!(
        tm.reduce(TurnEvent::Speech),
        [TurnCommand::CancelPause, TurnCommand::Hush]
    );
    assert_eq!(tm.reduce(TurnEvent::Reply("Late".into())), []);
    assert!(!tm.snapshot().playing);
    assert_eq!(tm.reduce(TurnEvent::Ready(true)), []);
    tm.reduce(TurnEvent::Silence);
    let generation = tm.snapshot().generation;
    assert_eq!(
        tm.reduce(TurnEvent::Elapsed(generation)),
        [TurnCommand::Take { use_whisper: true }]
    );
}

#[test]
fn voice_meter_rises_immediately_decays_linearly_and_throttles_to_20hz() {
    let mut meter = VoiceMeter::default();
    assert_eq!(meter.take(0.5, 25), None);
    let peak = meter.take(0.5, 25).expect("50ms reached");
    assert!(peak > 0.85, "{peak}");
    assert_eq!(meter.take(0.0, 25), None);
    let decayed = meter.take(0.0, 25).expect("second 50ms tick");
    assert!(
        decayed < peak && decayed > peak - 0.15,
        "{decayed} vs {peak}"
    );
}

#[test]
fn turn_machine_recovers_after_failure_on_next_speech_or_reply() {
    let mut tm = TurnMachine::new(300);
    assert_eq!(
        tm.reduce(TurnEvent::Failed("recognizer busy".into())),
        [
            TurnCommand::CancelPause,
            TurnCommand::Discard,
            TurnCommand::Hush
        ]
    );
    assert_eq!(tm.snapshot().failure.as_deref(), Some("recognizer busy"));

    // Subsequent speech clears the failure and resumes turn-taking.
    assert_eq!(tm.reduce(TurnEvent::Speech), [TurnCommand::CancelPause]);
    assert_eq!(tm.snapshot().failure, None);
    assert!(tm.snapshot().speaking);
    let generation = tm.snapshot().generation;
    assert_eq!(
        tm.reduce(TurnEvent::Silence),
        [TurnCommand::SchedulePause {
            delay_ms: 300,
            generation
        }]
    );
    assert_eq!(
        tm.reduce(TurnEvent::Elapsed(generation)),
        [TurnCommand::Take { use_whisper: false }]
    );

    // A subsequent failure also clears when the agent replies.
    tm.reduce(TurnEvent::Failed("transient network".into()));
    assert_eq!(tm.snapshot().failure.as_deref(), Some("transient network"));
    assert_eq!(
        tm.reduce(TurnEvent::Reply("Back online.".into())),
        [TurnCommand::Play("Back online.".into())]
    );
    assert_eq!(tm.snapshot().failure, None);
    assert!(tm.snapshot().playing);
}
