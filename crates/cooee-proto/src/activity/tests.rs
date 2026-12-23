use super::*;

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
