use super::{Draft, HistoryLine, MessageHit, Phase, Search};
use crate::features::chat::draft::Composer;

fn hit(item: u64) -> MessageHit {
    MessageHit {
        item,
        thread: "a".into(),
        at: 1,
        parts: vec![],
        who: "reply".into(),
    }
}

#[test]
fn late_answers_after_edits_and_escape_are_discarded() {
    let mut state = Search::default();
    state.reveal(None);
    state.edit("a".into());
    let first = state.revision;
    state.edit("apple".into());
    state.complete(first, Some(vec![hit(1)]));
    assert_eq!(state.hits, []);
    let second = state.revision;
    state.complete(second, Some(vec![hit(2)]));
    assert_eq!(state.hits, [hit(2)]);
    state.close();
    state.complete(second, Some(vec![hit(2)]));
    assert!(state.hits.is_empty() && state.query.is_empty());
    state.reveal(Some("a".into()));
    state.edit("z".repeat(1025));
    assert!(state.phase == Phase::Shorter);
}

#[test]
fn only_the_exact_requested_item_can_be_highlighted() {
    let mut state = Search::default();
    let ticket = state.request(hit(9));
    let next = state.request(hit(20));
    let line = |id| HistoryLine {
        id,
        who: "owner".into(),
        text: "hello".into(),
        at: 0,
    };
    state.received(ticket, vec![line(9)]);
    assert!(state.visit.as_ref().is_some_and(|v| v.lines.is_empty()));
    state.received(next, vec![line(21)]);
    assert!(state.visit.as_ref().is_some_and(|v| v.failed));
    let retry = state.request(hit(20));
    state.received(retry, vec![line(19), line(20), line(21)]);
    assert!(
        state
            .visit
            .as_ref()
            .is_some_and(|v| !v.failed && v.lines.len() == 3)
    );
}

#[test]
fn a_search_does_not_move_a_draft_into_another_conversation() {
    let mut state = Search::default();
    let mut text = Composer::default();
    state.switch(&mut text, Draft::Thread("a".into()));
    text.insert("For Chief");
    state.reveal(Some("a".into()));
    state.edit("apple".into());
    state.close();
    assert_eq!(text.text(), "For Chief");
    state.switch(&mut text, Draft::Thread("b".into()));
    assert_eq!(text.text(), "");
    state.switch(&mut text, Draft::Thread("a".into()));
    assert_eq!(text.text(), "For Chief");
}

#[test]
fn new_chat_drafts_and_files_are_isolated_by_persona_and_thread() {
    use crate::features::chat::draft::AttachedFile;
    let mut state = Search::default();
    let mut editor = Composer::default();
    state.switch(&mut editor, Draft::New("a".into()));
    editor.insert("Only for A");
    editor.attach(AttachedFile {
        name: "a.txt".into(),
        data: vec![1],
    });
    for target in [
        Draft::New("b".into()),
        Draft::Thread("a".into()),
        Draft::Unassigned,
    ] {
        state.switch(&mut editor, target);
        assert!(editor.text().is_empty() && editor.files().is_empty());
    }
    state.switch(&mut editor, Draft::New("a".into()));
    assert_eq!(editor.text(), "Only for A");
    assert_eq!(editor.files()[0].name, "a.txt");
    let back = |text: &str, order| crate::features::chat::draft::Returned {
        random_id: text.into(),
        order,
        text: text.into(),
        files: Vec::new(),
    };
    state.give_back(&mut editor, Draft::Thread("b".into()), back("failed", 2));
    assert_eq!(editor.text(), "Only for A");
    state.switch(&mut editor, Draft::Thread("b".into()));
    assert_eq!(editor.text(), "failed");
    state.give_back(&mut editor, Draft::Thread("b".into()), back("first", 1));
    assert_eq!(editor.text(), "first\nfailed");
}

#[test]
fn an_old_message_reads_as_its_chat_does() {
    use crate::features::chat::state::Row;
    let line = |id, who: &str| HistoryLine {
        id,
        who: who.into(),
        text: "hello".into(),
        at: 1_800_000_000_000,
    };
    let clock = cooee_proto::Clock {
        now_ms: 1_800_000_000_000,
        offset_min: 0,
    };
    let kinds = |lines: &[HistoryLine]| {
        let rows = super::reader::rows(lines, clock);
        let kind = |r: &Row| match r {
            Row::Day(_) => "day".to_owned(),
            Row::You { .. } => "you".to_owned(),
            Row::Speaker { bot } => bot.clone(),
            Row::Agent { mark, .. } => format!("said {}", mark.as_ref().map_or(0, |m| m.item)),
            other => format!("{other:?}"),
        };
        rows.iter().map(kind).collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(&[line(1, "owner"), line(2, "reply"), line(3, "reply")]),
        ["day", "you", "said 2", "said 3"]
    );
    assert_eq!(
        kinds(&[line(1, "owner"), line(2, "p2"), line(3, "p2")]),
        ["day", "you", "p2", "said 2", "said 3"]
    );
}
