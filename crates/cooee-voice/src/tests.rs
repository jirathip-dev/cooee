//! Legacy `ChatVoiceTests` and `CallPartsTests`, against the pure reducer.

use super::*;
use crate::{Via, action::Kind};

fn item(id: u64, at: u64, body: Body) -> Item {
    Item {
        id,
        at,
        seq: 0,
        speaker: String::new(),
        body,
        reactions: Vec::new(),
    }
}

fn you(id: u64, at: u64, text: &str, via: Option<Via>) -> Item {
    let body = Body::You {
        text: text.to_owned(),
        random_id: format!("r{id}"),
        files: Vec::new(),
        routine: None,
        via,
    };
    item(id, at, body)
}

fn agent(id: u64, at: u64, text: &str) -> Item {
    let body = Body::Agent {
        text: text.to_owned(),
        stop_reason: String::new(),
    };
    item(id, at, body)
}

fn tool(id: u64, at: u64, title: &str) -> Item {
    let body = Body::Tool {
        call: format!("c{id}"),
        subject: title.to_owned(),
        action: Kind::Other,
        status: "completed".to_owned(),
        ended: None,
        ruled: None,
    };
    item(id, at, body)
}

fn chat() -> Voice {
    Voice {
        thread: Some("a1".to_owned()),
        ..Voice::default()
    }
}

#[test]
fn a_tap_dictates_and_the_second_tap_sends_what_it_heard_as_the_chats_message() {
    let mut v = chat();
    assert_eq!(v.reduce(Event::Mic), [Effect::Dictate, Effect::Meter]);
    assert_eq!(v.dictation, Some(Dictation::default()));
    let forming = Heard {
        settled: "Rerun the export".into(),
        pending: "with Q3".into(),
    };
    assert_eq!(v.reduce(Event::Heard(forming.clone())), []);
    assert_eq!(v.dictation.as_ref().map(|d| &d.heard), Some(&forming));
    assert_eq!(
        v.reduce(Event::Mic),
        [
            Effect::StopDictating,
            Effect::StopMeter,
            Effect::Send("Rerun the export with Q3".into())
        ]
    );
    assert_eq!(v.dictation, None);
}

#[test]
fn a_dictation_that_heard_nothing_sends_nothing() {
    let mut v = chat();
    v.reduce(Event::Mic);
    assert_eq!(
        v.reduce(Event::Mic),
        [Effect::StopDictating, Effect::StopMeter]
    );
    assert_eq!(v.dictation, None);
}

#[test]
fn a_call_sends_each_utterance_as_a_voice_turn_and_speaks_the_reply() {
    let mut v = chat();
    assert_eq!(v.reduce(Event::Start(9)), [Effect::Hear, Effect::Meter]);
    assert_eq!(v.call, Some(Calling::new(9)));
    let said = Effect::Say {
        thread: "a1".into(),
        text: "Why the drop?".into(),
        queue: false,
    };
    assert_eq!(v.reduce(Event::Said("Why the drop?".into())), [said]);
    let reply = agent(6, 9, "It's **deferred**.");
    assert_eq!(
        v.reduce(Event::Item(Box::new(reply.clone()))),
        [Effect::Speak("It's deferred.".into())]
    );
    let call = v.call.clone().unwrap();
    assert_eq!(
        (call.items, call.speaking.as_deref()),
        (vec![reply.clone()], Some("It's deferred."))
    );
    assert_eq!(v.reduce(Event::Spoken), []);
    assert_eq!(v.call.as_ref().unwrap().speaking, None);
    assert_eq!(
        v.reduce(Event::Item(Box::new(reply))),
        [],
        "a reply is spoken once"
    );
    assert_eq!(v.reduce(Event::Shown(false)), []);
    assert!(!v.call.as_ref().unwrap().shown);
    assert_eq!(v.reduce(Event::Start(10)), []);
    assert!(v.call.as_ref().unwrap().shown, "start brings the call back");
    assert_eq!(
        v.reduce(Event::End),
        [
            Effect::StopHearing,
            Effect::StopSpeaking,
            Effect::StopMeter,
            Effect::Hush
        ]
    );
    assert_eq!(v.call, None);
}

#[test]
fn mute_stops_hearing_the_speaker_toggles_and_a_working_turn_queues_what_was_said() {
    let mut v = chat();
    v.reduce(Event::Start(0));
    assert_eq!(v.reduce(Event::Mute), [Effect::StopHearing]);
    assert_eq!(v.reduce(Event::Mute), [Effect::Hear]);
    assert_eq!(v.reduce(Event::Speaker), [Effect::Speaker(true)]);
    assert_eq!(v.reduce(Event::Speaker), [Effect::Speaker(false)]);
    v.working = true;
    let queued = v.reduce(Event::Said("and Q4?".into()));
    assert!(
        matches!(&queued[..], [Effect::Say { queue: true, .. }]),
        "{queued:?}"
    );
    let mut draft = Voice::default();
    assert_eq!(draft.reduce(Event::Start(0)), [], "no thread yet: no call");
    assert_eq!(draft.reduce(Event::Mute), []);
}

#[test]
fn the_calls_bird_hears_the_voice_level() {
    let mut v = chat();
    v.reduce(Event::Start(0));
    v.reduce(Event::Level(0.7));
    assert!((v.call.as_ref().unwrap().level - 0.7).abs() < f32::EPSILON);
    v.reduce(Event::Level(0.0));
    assert!(v.call.as_ref().unwrap().level.abs() < f32::EPSILON);
    assert_eq!(v.reduce(Event::End).last(), Some(&Effect::Hush));
    assert_eq!(v.reduce(Event::Level(0.9)), []);
}

#[test]
fn the_voice_level_rises_at_once_falls_slowly_and_silence_rests() {
    let mut level = Level::default();
    assert!(level.heard(0.0).abs() < f32::EPSILON);
    let loud = level.heard(0.3);
    assert!(loud > 0.8, "{loud}");
    let falling = level.heard(0.0);
    assert!(falling > 0.3 && falling < loud, "{falling}");
    for _ in 0..20 {
        level.heard(0.0);
    }
    assert!(level.level() < 0.001);
}

#[test]
fn voice_turns_group_into_one_call_with_its_tool_steps_until_a_typed_message() {
    let items = [
        you(1, 0, "Find Birch.", None),
        you(2, 1_000, "What did the 10-Q say?", Some(Via::Voice)),
        tool(3, 2_000, "fetch sec.gov"),
        agent(4, 3_000, "Birch is 14%."),
        you(5, 4_000, "Why?", Some(Via::Voice)),
        tool(6, 5_000, "read notes"),
        agent(7, 253_000, "Deferred."),
        you(8, 254_000, "Write it up.", None),
    ];
    let line = |you, text: &str| Line {
        you,
        text: text.to_owned(),
    };
    let lines = vec![
        line(true, "What did the 10-Q say?"),
        line(false, "Birch is 14%."),
        line(true, "Why?"),
        line(false, "Deferred."),
    ];
    let call = Call {
        id: 2,
        seconds: 252,
        lines,
        tools: 2,
    };
    assert_eq!(
        Call::parts(&items),
        [
            Part {
                items: vec![items[0].clone()],
                ..Part::default()
            },
            Part {
                call: Some(call),
                items: vec![items[2].clone(), items[5].clone()],
                last: false
            },
            Part {
                items: vec![items[7].clone()],
                last: true,
                ..Part::default()
            },
        ]
    );
    assert_eq!(Call::parts(&[]), []);
}

#[test]
fn a_reply_is_spoken_without_its_markdown_marks() {
    assert_eq!(plain("It's **deferred**."), "It's deferred.");
    assert_eq!(plain("*a* _b_ `c` ~~d~~"), "a b c d");
    assert_eq!(
        plain("see [the 10-Q](https://sec.gov/x) now"),
        "see the 10-Q now"
    );
    assert_eq!(
        plain("snake_case stays, \\*kept\\*"),
        "snake_case stays, *kept*"
    );
    assert_eq!(plain("[not a link] ok"), "[not a link] ok");
}
