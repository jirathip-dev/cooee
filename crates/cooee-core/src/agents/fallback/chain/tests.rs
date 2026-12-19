use super::*;

fn s(agent: &str, account: Option<&str>) -> Seat {
    Seat {
        agent: agent.to_owned(),
        account: account.map(str::to_owned),
    }
}

fn capped(agent: &str, account: &str, resets: &str) -> Capped {
    Capped {
        agent: agent.to_owned(),
        account: account.to_owned(),
        resets: resets.to_owned(),
    }
}

fn ids(b: &Body) -> (String, Vec<(String, String)>) {
    let Body::Approval { tool, options, .. } = b else {
        panic!("{b:?}")
    };
    let o = options.iter().map(|o| (o.id.clone(), o.name.clone()));
    (tool.clone(), o.collect())
}

#[test]
fn a_chain_is_the_persona_then_its_fallback_each_agent_once_and_not_the_running_one() {
    let p = Agent {
        id: "coder".into(),
        agent: "claude-acp".into(),
        account: Some("work".into()),
        fallback: vec![
            s("codex-acp", None),
            s("claude-acp", Some("home")),
            s("codex-acp", Some("side")),
            s("antigravity-acp", None),
        ],
        ..Agent::default()
    };
    let mut t = Thread {
        profile: "coder".into(),
        agent: "claude-acp".into(),
        ..Thread::default()
    };
    let personas = [p];
    let want = [s("codex-acp", None), s("antigravity-acp", None)];
    assert_eq!(chain(&personas, &t), want);
    t.agent = "codex-acp".into();
    let want = [s("claude-acp", Some("work")), s("antigravity-acp", None)];
    assert_eq!(chain(&personas, &t), want);
    t.room = "r1".into();
    assert!(chain(&personas, &t).is_empty(), "a room has no chain");
    t.room.clear();
    t.profile = "gone".into();
    assert_eq!(chain(&personas, &t), []);
}

#[test]
fn the_card_offers_each_seat_marks_the_capped_ones_and_ends_with_wait() {
    let hit = hit("claude-acp", "work", "3pm");
    assert_eq!(hit, "claude-acp · work capped until 3pm");
    assert_eq!(
        super::hit("claude-acp", AUTO, ""),
        "every claude-acp account is limited"
    );
    let others = [s("codex-acp", None), s("antigravity-acp", Some("a"))];
    let all = [
        capped("claude-acp", "work", "3pm"),
        capped("codex-acp", "", ""),
    ];
    let (text, options) = ids(&card(&hit, &others, &all));
    assert_eq!(text, format!("{hit}, continue on"));
    let want = [
        ("codex-acp", "codex-acp (capped)"),
        ("antigravity-acp · a", "antigravity-acp · a"),
        ("wait", "wait"),
    ];
    let want: Vec<(String, String)> = want.map(|(a, b)| (a.into(), b.into())).into();
    assert_eq!(options, want);
    let all = [
        capped("claude-acp", "work", "3pm"),
        capped("codex-acp", "", ""),
    ];
    let (text, _) = ids(&card(&hit, &others[..1], &all));
    assert_eq!(
        text,
        format!(
            "{hit}: every agent in this chat's chain is capped; claude-acp · work resets first, 3pm"
        )
    );
}

#[test]
fn a_pick_names_a_seat_of_an_open_fallback_card_only() {
    let others = [s("codex-acp", None), s("claude-acp", Some("home"))];
    let open = card("x", &others, &[]);
    assert_eq!(picked(&open, "codex-acp"), Some(s("codex-acp", None)));
    assert_eq!(
        picked(&open, "claude-acp · home"),
        Some(s("claude-acp", Some("home")))
    );
    assert_eq!(picked(&open, WAIT), None);
    assert_eq!(picked(&open, "gemini-acp"), None);
    let mut answered = open.clone();
    if let Body::Approval { chosen, .. } = &mut answered {
        *chosen = Some("codex-acp".into());
    }
    assert_eq!(picked(&answered, "codex-acp"), None);
    let mut other = open;
    if let Body::Approval { card, .. } = &mut other {
        card.form = None;
    }
    assert_eq!(picked(&other, "codex-acp"), None);
    assert_eq!(waited(WAIT), Ok(Some("waiting for its reset".into())));
    assert_eq!(waited("x"), Err("no x in this chat's chain".into()));
}

#[test]
fn a_seat_is_capped_once_and_forgotten_when_it_replies() {
    let mut all = Vec::new();
    cap(&mut all, "claude-acp", "", "3pm");
    cap(&mut all, "claude-acp", "", "4pm");
    cap(&mut all, "codex-acp", "", "");
    assert_eq!(
        all,
        [capped("claude-acp", "", "4pm"), capped("codex-acp", "", "")]
    );
    assert!(uncap(&mut all, "claude-acp", ""));
    assert!(!uncap(&mut all, "claude-acp", ""));
    assert_eq!(all.len(), 1);
}
