use std::fs;

use super::*;

fn store(name: &str) -> Store {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-history-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    Store::open(&dir).unwrap()
}

fn item(id: u64, at: u64, body: Body) -> Item {
    Item {
        id,
        at,
        seq: 0,
        speaker: String::new(),
        reactions: Vec::new(),
        body,
    }
}

fn you(text: &str) -> Body {
    Body::You {
        text: text.to_owned(),
        random_id: String::new(),
        files: Vec::new(),
        routine: None,
        via: None,
        aside: false,
    }
}

fn agent(text: &str) -> Body {
    Body::Agent {
        text: text.to_owned(),
        stop_reason: "end_turn".to_owned(),
    }
}

fn tool(title: &str) -> Body {
    Body::Tool {
        call: "c".to_owned(),
        subject: title.to_owned(),
        action: crate::action::Kind::Other,
        status: "completed".to_owned(),
        ended: None,
        ruled: None,
    }
}

#[test]
fn a_search_finds_a_past_message_newest_first_within_the_caps() {
    let s = store("search");
    let day = 86_400_000;
    for n in 0..8u64 {
        let id = format!("t{n}");
        s.append(&id, &item(1, n * day, you("hello there")))
            .unwrap();
        let long = format!("{} the Kiwi recipe {}", "x ".repeat(300), "y ".repeat(300));
        s.append(&id, &item(2, n * day + 1, agent(&long))).unwrap();
        s.append(&id, &item(3, n * day + 2, tool("kiwi grep")))
            .unwrap();
    }
    let ids: Vec<String> = (0..8).map(|n| format!("t{n}")).collect();
    let got = search(&s, &ids, "KIWI recipe", 9).unwrap();
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines.len(), HITS, "{got}");
    assert!(lines[0].starts_with("t7 1970-01-08: "), "{got}");
    assert!(lines[4].starts_with("t3 1970-01-04: "), "{got}");
    for l in &lines {
        let snippet = l.split_once(": ").unwrap().1;
        assert!(snippet.chars().count() <= SNIPPET, "{l}");
        assert!(snippet.contains("Kiwi recipe"), "{l}");
    }
    assert_eq!(search(&s, &ids, "kiwi", 2).unwrap().lines().count(), 2);
    assert_eq!(search(&s, &ids, "grep", 5).unwrap(), "no match");
    for blank in ["", "  \t "] {
        assert!(
            hits(&s, &ids, blank, (5, 6)).unwrap().is_empty(),
            "{blank:?}"
        );
    }
    let found = hits(&s, &ids, "KIWI recipe", (1, 6)).unwrap();
    let [hit] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert_eq!(
        (hit.thread.as_str(), hit.item, hit.who.as_str()),
        ("t7", 2, "reply")
    );
    assert!(hit.snippet.starts_with("x the Kiwi recipe"), "{hit:?}");
    assert_eq!(hit.marks, vec![[6, 10], [11, 17]]);
}

#[test]
fn a_hit_shows_its_words_without_their_marks() {
    let s = store("search-plain");
    s.append(
        "t",
        &item(1, 1, agent("## Ferries\n- The **9:20** is `quick`")),
    )
    .unwrap();
    let found = hits(&s, &["t".to_owned()], "9:20", (1, 60)).unwrap();
    assert_eq!(found[0].snippet, "Ferries The 9:20 is quick");
    assert_eq!(found[0].marks, vec![[12, 16]]);
}

#[test]
fn a_hit_after_a_letter_that_lowercases_longer_starts_and_marks_at_the_word() {
    let s = store("search-fold");
    let text = format!("{} the Kiwi pie", "İ".repeat(40));
    s.append("t", &item(1, 1, agent(&text))).unwrap();
    let found = hits(&s, &["t".to_owned()], "kiwi", (1, 4)).unwrap();
    let [hit] = found.as_slice() else {
        panic!("{found:?}")
    };
    assert!(hit.snippet.starts_with("the Kiwi"), "{hit:?}");
    assert_eq!(hit.marks, vec![[4, 8]]);
    let marked: String = hit.snippet.chars().skip(4).take(4).collect();
    assert_eq!(marked, "Kiwi");
}

#[test]
fn a_read_leaves_out_tool_rows_and_pages_with_before() {
    let s = store("read");
    let mut n = 0;
    for turn in 0..40 {
        for body in [
            you(&format!("ask {turn} {}", "a".repeat(100))),
            tool("cat secret.txt"),
            agent(&format!("answer {turn} {}", "b".repeat(100))),
        ] {
            n += 1;
            s.append("t1", &item(n, 1_762_819_200_000, body)).unwrap();
        }
    }
    let first = read(&s, "t1", None).unwrap();
    assert!(first.chars().count() <= PAGE);
    assert!(!first.contains("cat secret.txt"));
    assert!(first.contains("2025-11-11 reply: answer 39"), "{first}");
    let cursor = first.lines().last().unwrap();
    let before: u64 = cursor
        .strip_prefix("older: before=")
        .unwrap()
        .parse()
        .unwrap();
    let second = read(&s, "t1", Some(before)).unwrap();
    assert!(second.chars().count() <= PAGE);
    let oldest_first = first.lines().next().unwrap();
    assert!(!second.contains(oldest_first), "pages overlap");
    let mut all = String::new();
    let mut page = Some(None);
    while let Some(b) = page {
        let got = read(&s, "t1", b).unwrap();
        page = got
            .lines()
            .last()
            .and_then(|l| l.strip_prefix("older: before="))
            .map(|b| Some(b.parse().unwrap()));
        all = got + "\n" + &all;
    }
    assert!(all.contains("owner: ask 0 ") && all.contains("reply: answer 0 "));
}

#[test]
fn a_handoff_keeps_the_first_message_and_the_newest_turns_in_the_cap_without_tool_rows() {
    let s = store("handoff");
    s.append("t1", &item(1, 1, you(&"f".repeat(900)))).unwrap();
    for n in 0..40u64 {
        s.append("t1", &item(2 + n * 2, 2, tool("cat secret.txt")))
            .unwrap();
        let reply = agent(&format!("answer {n} {}", "b".repeat(100)));
        s.append("t1", &item(3 + n * 2, 3, reply)).unwrap();
    }
    let got = handoff(&s, "t1", 1000).unwrap();
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines[1], format!("Its first message: {}", "f".repeat(500)));
    assert!(!got.contains("cat secret.txt"), "{got}");
    let turns: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|l| l.starts_with("reply: "))
        .collect();
    let kept: usize = turns.iter().map(|l| l.chars().count() + 1).sum();
    assert!(kept <= 1000 && turns.len() == 8, "{got}");
    assert!(turns[0].starts_with("reply: answer 32 ") && turns[7].starts_with("reply: answer 39 "));
    assert_eq!(
        lines.last(),
        Some(&"Older turns: your history tool, thread t1")
    );
}

#[test]
fn new_history_is_the_newest_20000_characters_after_the_mark_and_none_without_an_owner_turn() {
    let s = store("since");
    let prompt = Body::You {
        text: "a routine's prompt".to_owned(),
        random_id: String::new(),
        files: Vec::new(),
        routine: Some(crate::routines::Mark {
            id: "consolidate".to_owned(),
            name: "Consolidation".to_owned(),
        }),
        via: None,
        aside: false,
    };
    s.append("t1", &item(1, 10, you("old"))).unwrap();
    s.append("t1", &item(2, 20, prompt)).unwrap();
    s.append("t1", &item(3, 30, agent("a reply"))).unwrap();
    let ids = vec!["t1".to_owned(), "t2".to_owned()];
    assert_eq!(
        since(&s, &ids, (10, true)).unwrap(),
        None,
        "no owner turn after 10"
    );
    let (reply, _) = since(&s, &ids, (10, false)).unwrap().unwrap();
    assert_eq!(
        reply, "t1 1970-01-01 reply: a reply",
        "a heartbeat reads replies too"
    );
    let (text, newest) = since(&s, &ids, (0, true)).unwrap().unwrap();
    assert_eq!(newest, 30);
    assert_eq!(
        text,
        "t1 1970-01-01 owner: old\nt1 1970-01-01 reply: a reply"
    );
    for n in 0..300u64 {
        s.append(
            "t2",
            &item(
                n + 1,
                100 + n,
                you(&format!("turn {n} {}", "w".repeat(100))),
            ),
        )
        .unwrap();
    }
    let (text, newest) = since(&s, &ids, (30, true)).unwrap().unwrap();
    assert!(text.chars().count() <= NEW, "{}", text.chars().count());
    assert_eq!(newest, 399);
    assert!(
        text.ends_with(&format!("turn 299 {}", "w".repeat(100))),
        "newest kept"
    );
    assert!(
        !text.contains("turn 0 ") && !text.contains("a reply"),
        "oldest dropped"
    );
    assert_eq!(
        since(&s, &ids, (newest, false)).unwrap(),
        None,
        "nothing after the newest"
    );
}

#[test]
#[ignore = "nightly perf gate (local/perf)"]
fn a_search_over_1000_threads_stays_under_200_ms() {
    drop(store("perf"));
    let ids: Vec<String> = (0..1000).map(|n| format!("t{n:x}")).collect();
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-history-perf-{}", std::process::id())),
    );
    for (n, id) in (0u64..).zip(&ids) {
        let mut lines = String::new();
        for k in 0..10 {
            let asked = you(&format!("question {k} of thread {n}"));
            for i in [item(2 * k + 1, n, asked), item(2 * k + 2, n, tool("ls"))] {
                lines += &(serde_json::to_string(&i).unwrap() + "\n");
            }
        }
        fs::write(dir.join(format!("threads/{id}.jsonl")), lines).unwrap();
    }
    let s = Store::open(&dir).unwrap();
    let start = crate::clock::instant();
    let got = search(&s, &ids, "question 9 thread 999", 5).unwrap();
    let ms = start.elapsed().as_millis();
    assert!(got.starts_with("t3e7 "), "{got}");
    if option_env!("GATEKEEPER_HOST") == Some("ci") {
        assert!(ms < 200, "{ms} ms");
    } else {
        crate::note!("search over 1000 threads: {ms} ms");
    }
}
