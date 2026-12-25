use cooee_core::{Summary, write_private};

use super::*;
use crate::{
    apns::tests::{apns, fake_apns, p8, paired},
    crypto::tests::new_key,
    key::tests::dir,
};

fn row(id: &str, state: &str) -> Summary {
    Summary {
        id: id.to_owned(),
        title: format!("{id} title"),
        agent: "agent".to_owned(),
        state: state.to_owned(),
        last: format!("{id} line"),
        ..Summary::default()
    }
}

#[test]
fn asks_rank_over_failed_over_running_and_the_rest_count_as_plus_n() {
    let named = Summary {
        persona_name: "Researcher".to_owned(),
        ..row("ask", "blocked")
    };
    let rows = [
        row("r1", "working"),
        row("f", "error"),
        row("r2", "working"),
        named,
        row("d", "done"),
    ];
    let top = rank(&rows, |id| if id == "ask" { 7 } else { 0 }).unwrap();
    assert_eq!(
        (
            top.kind.as_str(),
            top.thread.as_str(),
            top.name.as_str(),
            top.since
        ),
        ("ask", "ask", "Researcher", 7)
    );
    assert_eq!(
        (top.line.as_str(), top.more.as_str()),
        ("ask line", "+1 failed · +2 running")
    );

    let top = rank(&rows[..1], |_| 0).unwrap();
    assert_eq!(
        (top.kind.as_str(), top.name.as_str(), top.more.as_str()),
        ("running", "agent", "")
    );
    let failed = rank(
        &[row("r1", "working"), row("f", "error"), row("g", "error")],
        |_| 0,
    )
    .unwrap();
    assert_eq!(
        (failed.thread.as_str(), failed.more.as_str()),
        ("f", "+1 failed · +1 running")
    );
    let asks = rank(
        &[
            row("a", "blocked"),
            row("b", "blocked"),
            row("c", "blocked"),
        ],
        |_| 0,
    )
    .unwrap();
    assert_eq!(asks.more, "+2 asks");
    let archived = Summary {
        archived: true,
        ..row("old", "blocked")
    };
    assert_eq!(rank(&[archived, row("d", "done")], |_| 0), None);
}

#[test]
fn a_new_last_line_waits_15_s_but_a_start_a_change_an_ask_or_an_end_goes_at_once() {
    let running = rank(&[row("r", "working")], |_| 0).unwrap();
    let said = Shown {
        line: "next line".to_owned(),
        ..running.clone()
    };
    let sent = (running.clone(), 1_000);
    assert_eq!(due(None, None, 0), None);
    assert_eq!(due(None, Some(&running), 0), Some(Event::Start));
    assert_eq!(due(Some(&sent), Some(&running), 60_000), None);
    assert_eq!(due(Some(&sent), Some(&said), 15_999), None);
    assert_eq!(due(Some(&sent), Some(&said), 16_000), Some(Event::Update));
    let ask = rank(&[row("a", "blocked"), row("r", "working")], |_| 0).unwrap();
    assert_eq!(due(Some(&sent), Some(&ask), 1_001), Some(Event::Update));
    let two = rank(&[row("r", "working"), row("s", "working")], |_| 0).unwrap();
    assert_eq!(due(Some(&sent), Some(&two), 1_001), Some(Event::Update));
    assert_eq!(due(Some(&sent), None, 1_001), Some(Event::End));
}

#[test]
fn the_glance_lists_asks_and_running_turns_as_of_its_time() {
    fn ids(v: &[Glanced]) -> Vec<&str> {
        v.iter().map(|r| r.thread.as_str()).collect()
    }
    let rows = [
        row("a", "blocked"),
        row("r", "working"),
        row("m", "working"),
        row("d", "done"),
        row("e", "error"),
    ];
    let g = overview(&rows, |id| u64::from(id.as_bytes()[0]), 42);
    assert_eq!(g.at, 42);
    assert_eq!(ids(&g.asks), ["a"]);
    assert_eq!(ids(&g.blocked), Vec::<&str>::new());
    assert_eq!(ids(&g.running), ["r", "m"]);
    let json = serde_json::to_value(&g).unwrap();
    assert_eq!(
        json["asks"][0],
        serde_json::json!({"thread": "a", "title": "a title", "persona": "", "name": "agent",
            "line": "a line", "since": 97})
    );
}

#[test]
fn activity_tokens_are_kept_one_per_device_and_kind_and_a_bad_one_is_refused() {
    let push = Push::new(&dir("activity-tokens"));
    let tok = |c: &str| c.repeat(64);
    push.register_activity("a", &tok("A"), None, None).unwrap();
    push.register_activity("a", &tok("b"), Some("x".into()), Some(ApnsEnv::Sandbox))
        .unwrap();
    push.register_activity("a", &tok("c"), Some("y".into()), None)
        .unwrap();
    push.register_activity("b", &tok("d"), None, None).unwrap();
    let bad = push
        .register_activity("a", "not hex", None, None)
        .unwrap_err();
    assert_eq!(bad.kind(), io::ErrorKind::InvalidInput);
    let kept: Vec<(String, String, Option<String>)> = Push::new(&push.data)
        .activity_tokens()
        .into_iter()
        .map(|t| (t.device, t.token, t.activity))
        .collect();
    assert_eq!(
        kept,
        [
            ("a".into(), tok("a"), None),
            ("a".into(), tok("c"), Some("y".into())),
            ("b".into(), tok("d"), None)
        ]
    );
    assert!(push.data.join("activity.json").is_file());
    push.unregister_activity("a").unwrap();
    push.unregister_activity("a").unwrap();
    let left: Vec<String> = push
        .activity_tokens()
        .into_iter()
        .map(|t| t.device)
        .collect();
    assert_eq!(left, ["b"]);
}

#[test]
fn a_start_goes_to_the_push_to_start_token_and_an_end_to_the_update_token_which_it_drops() {
    let dir = dir("activity-send");
    let ids = paired(&dir, 1);
    let (url, got) = fake_apns(|_| (200, ""));
    write_private(&dir.join("apns.p8"), p8(&new_key()).as_bytes()).unwrap();
    let push = Push::new(&dir).with_apns(Some(apns(&url)));
    let (start, update) = ("a".repeat(64), "b".repeat(64));
    push.register_activity(&ids[0], &start, None, None).unwrap();
    push.register_activity("unpaired", &"c".repeat(64), None, None)
        .unwrap();
    let shown = rank(&[row("r", "working"), row("s", "working")], |_| 5).unwrap();

    assert_eq!(
        push.send_activity(Event::Start, &shown).unwrap(),
        Vec::<String>::new()
    );
    let (head, body) = got.recv().unwrap();
    assert!(
        head.starts_with(&format!("post /3/device/{start} ")),
        "{head}"
    );
    for h in [
        "apns-push-type: liveactivity",
        "apns-topic: dev.cooee.app.push-type.liveactivity",
    ] {
        assert!(head.contains(&format!("{h}\r\n")), "{h} in {head}");
    }
    let aps = &serde_json::from_str::<serde_json::Value>(&body).unwrap()["aps"];
    assert_eq!(
        (&aps["event"], &aps["attributes-type"]),
        (&"start".into(), &"CooeeActivity".into())
    );
    assert_eq!(aps["content-state"]["more"], "+1 running");
    assert_eq!(aps["alert"]["title"], "r title");

    push.register_activity(&ids[0], &update, Some("act".into()), None)
        .unwrap();
    push.send_activity(Event::End, &shown).unwrap();
    let (head, body) = got.recv().unwrap();
    assert!(
        head.starts_with(&format!("post /3/device/{update} ")),
        "{head}"
    );
    let aps = &serde_json::from_str::<serde_json::Value>(&body).unwrap()["aps"];
    assert_eq!(aps["event"], "end");
    assert!(aps["dismissal-date"].as_u64().unwrap() >= aps["timestamp"].as_u64().unwrap() + 900);
    assert!(got.try_recv().is_err());
    let left: Vec<String> = push
        .activity_tokens()
        .into_iter()
        .map(|t| t.token)
        .collect();
    assert_eq!(left, [start, "c".repeat(64)]);
}
