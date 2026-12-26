use super::*;

fn approval() -> Body {
    Body::Approval {
        tool: "Ship it?".to_owned(),
        options: Vec::new(),
        tapped: None,
        chosen: None,
        card: Card::default(),
    }
}

#[test]
fn an_approval_is_tapped_once_and_never_after_shed_chose() {
    let mut chat = Chat::default();
    let mut body = approval();
    if let Body::Approval { chosen, .. } = &mut body {
        *chosen = Some("yes".to_owned());
    }
    let chosen = chat.push(1, 0, body).id;
    let id = chat.push(1, 0, approval()).id;
    assert!(chat.tap(chosen, "no", "iPhone", 99).is_none());
    let tapped = chat.tap(id, "no", "iPhone", 99).unwrap();
    let Body::Approval {
        tapped,
        chosen,
        card,
        ..
    } = tapped.body
    else {
        unreachable!()
    };
    assert_eq!(
        (tapped.as_deref(), chosen, card.by.as_deref(), card.answered),
        (Some("no"), None, Some("iPhone"), Some(99))
    );
    assert!(chat.tap(id, "yes", "iPhone", 99).is_none(), "once");
}

#[test]
fn a_tool_call_then_text_then_another_tool_say_what_the_agent_does_until_the_reply_lands() {
    let mut chat = Chat::default();
    let call = |id: &str, title: &str, kind: &str| EventKind::ToolCall {
        id: id.to_owned(),
        title: title.to_owned(),
        status: "in_progress".to_owned(),
        kind: Some(kind.to_owned()),
        locations: Vec::new(),
        raw_input: None,
        parent_call: None,
        exit_code: None,
        output: None,
    };
    let text = EventKind::Text {
        text: "Found it. ".to_owned(),
        parent_call: None,
    };
    let reply = EventKind::Reply {
        text: "Found it.".to_owned(),
        stop_reason: "end_turn".to_owned(),
    };
    let events = [
        call("c1", "cargo test", "execute"),
        text,
        call("c2", "src/lib.rs", "read"),
        reply,
    ];
    let said: Vec<Option<String>> = (1..)
        .zip(events)
        .map(|(seq, e)| {
            chat.apply(1, seq, e, &Action::plain);
            chat.turn.doing.clone()
        })
        .collect();
    assert_eq!(
        said,
        [
            Some("Running cargo test".to_owned()),
            Some(Chat::TYPING.to_owned()),
            Some("Reading lib.rs".to_owned()),
            None,
        ]
    );
}

#[test]
fn session_events_carry_capabilities_effort_and_policy_while_leaving_unknown_absent() {
    let mut chat = Chat::default();
    let older = EventKind::Session(Box::default());
    assert_eq!(chat.apply(1, 1, older, &Action::plain), Vec::new());
    assert_eq!(chat.turn.capabilities, None);

    let caps = crate::shed_proto::Capabilities {
        effort: Some(true),
        mode: Some(false),
        steer: Some(true),
        ..Default::default()
    };
    let session = EventKind::Session(Box::new(crate::shed_proto::AcpSession {
        capabilities: caps,
        effort: Some("high".to_owned()),
        policy: Some(crate::shed_proto::Policy::Allow),
        ..Default::default()
    }));
    let changes = chat.apply(2, 2, session, &Action::plain);
    assert_eq!(changes.len(), 1);
    assert_eq!(chat.turn.capabilities, Some(caps));
    assert_eq!(chat.turn.effort.as_deref(), Some("high"));
    assert_eq!(chat.turn.policy, Some(crate::shed_proto::Policy::Allow));
}

#[test]
fn shed_s_answer_goes_to_its_newest_open_approval_not_a_stale_one_or_cooees_own() {
    let mut chat = Chat::default();
    let stale = chat.push(1, 0, approval()).id;
    chat.end(2, 0, Some("cancelled"));
    let now = chat.push(3, 0, approval()).id;
    let mut own = approval();
    if let Body::Approval { card, .. } = &mut own {
        card.form = Some("skill".to_owned());
    }
    let own = chat.push(4, 0, own).id;
    chat.approved(1, "yes".to_owned());
    let chosen = |id: u64| match &chat.items.iter().find(|i| i.id == id).unwrap().body {
        Body::Approval { chosen, .. } => chosen.clone(),
        _ => unreachable!(),
    };
    assert_eq!((chosen(stale), chosen(now)), (None, Some("yes".to_owned())));
    assert_eq!(
        chosen(own),
        None,
        "cooee's own card is not shed's to answer"
    );
}

#[test]
fn shed_s_answer_goes_to_the_approval_it_was_tapped_on_before_a_newer_one() {
    let mut chat = Chat::default();
    let mut ask = |at, id: &str| {
        let ask = EventKind::ApprovalRequest {
            id: id.to_owned(),
            tool: "Edit".to_owned(),
            options: Vec::new(),
            call: None,
            parent_call: None,
        };
        chat.apply(at, at, ask, &Action::plain);
        let item = chat.items.last().unwrap();
        let Body::Approval { card, .. } = &item.body else {
            unreachable!();
        };
        (item.id, card.reach.ask.clone())
    };
    let (first, second) = (ask(1, "q1"), ask(2, "q2"));
    assert_eq!(
        (first.1.as_deref(), second.1.as_deref()),
        (Some("q1"), Some("q2"))
    );
    assert_eq!(ask(3, "").1, None);
    chat.tap(first.0, "yes", "phone", 4);
    chat.approved(5, "yes".to_owned());
    let settled = |i: &&Item| {
        matches!(
            &i.body,
            Body::Approval {
                chosen: Some(_),
                ..
            }
        )
    };
    let settled: Vec<u64> = chat.items.iter().filter(settled).map(|i| i.id).collect();
    assert_eq!(settled, [first.0]);
}

#[test]
fn a_context_reading_without_a_window_never_reaches_an_app() {
    let usage = |json: &str| -> crate::shed_proto::AcpUsage { serde_json::from_str(json).unwrap() };
    let part = usage(r#"{"used":5}"#);
    let whole = usage(r#"{"used":5,"size":10}"#);
    let mut chat = Chat::default();
    let mut read = |u| chat.apply(1, 1, EventKind::Usage(u), &Action::plain).len();
    assert_eq!((read(part.clone()), read(whole.clone())), (0, 1));
    assert_eq!(read(part.clone()), 0, "it keeps the last whole one");
    assert_eq!(chat.turn.context, Some(whole));
    let session = crate::shed_proto::AcpSession {
        usage: Some(part),
        ..Default::default()
    };
    let mut turn = cooee_proto::Turn::default();
    assert!(!turn.apply_session(&session));
    let sent = serde_json::to_value(&turn).unwrap();
    assert!(
        sent.get("context").is_none(),
        "older apps can't read a part of one"
    );
}
