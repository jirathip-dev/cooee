use cooee_core::shed_proto::{ChildProc, EventKind, Method, Reported};
use shed_client::fake::Server;

use super::super::super::*;
use super::{away_while, calls, reply, summing, told, until};

const LEFT: &str = "running: sleep 600 (0m)";
const SAVED: &str = "end_turn; cloud sync: kept at refs/shed-cloud/abc";

fn reported(state: &str, note: Option<&str>) -> Reported {
    let left = ChildProc {
        pid: 7,
        command: "sleep 600".to_owned(),
        ..ChildProc::default()
    };
    Reported {
        state: state.to_owned(),
        note: note.map(str::to_owned),
        children: if note == Some(LEFT) {
            vec![left]
        } else {
            Vec::new()
        },
        ..Reported::default()
    }
}

fn live(_: &Hub, server: &Server, r: Reported) {
    server.with(|w| w.emit("cooee-t", EventKind::State(Box::new(r))));
}

fn looked(hub: &Hub, server: &Server, r: Reported) {
    server.with(|w| w.terminal("cooee-t").unwrap().reported = Some(r));
    hub.reattach().unwrap();
}

fn followed(_: &Hub, server: &Server, r: Reported) {
    away_while(server, |w| {
        w.terminal("cooee-t").unwrap().reported = Some(r);
    });
}

type Path = fn(&Hub, &Server, Reported);

const PATHS: [(&str, Path); 3] = [("live", live), ("looked", looked), ("followed", followed)];

type End = (&'static str, Option<&'static str>, bool);

const ENDS: [End; 11] = [
    ("done", Some("end_turn"), true),
    ("done", Some("stop_sequence"), true),
    ("done", Some(SAVED), true),
    (
        "done",
        Some("cloud sync: kept at refs/shed-cloud/abc"),
        true,
    ),
    ("done", None, true),
    ("hibernated", None, true),
    ("running", Some(LEFT), true),
    ("done", Some("cancelled"), false),
    ("done", Some("max_tokens; cloud sync: kept"), false),
    ("rate-limited", Some("3pm"), false),
    ("error", Some("no response"), false),
];

fn each(check: impl Fn(&str, Path, (usize, End)) + Sync) {
    for (path, tell) in PATHS {
        let check = &check;
        std::thread::scope(|all| {
            for end in ENDS.into_iter().enumerate() {
                all.spawn(move || check(path, tell, end));
            }
        });
    }
}

#[test]
fn the_end_shed_reports_settles_a_reply_the_same_live_and_on_reconnecting() {
    each(|path, tell, (n, (state, note, kept))| {
        let (hub, server, summary) = summing(&format!("ending-{path}-{n}"));
        reply(&server, "Book the hotel", "end_turn");
        until(|| hub.thread("t").unwrap().1.state == "done");
        tell(&hub, &server, reported(state, note));
        let got = told(summary);
        let want = kept.then_some("Book the hotel");
        assert_eq!(got.ok().as_deref(), want, "{path}: {state} {note:?}");
    });
}

#[test]
fn the_end_shed_reports_ends_the_wait_when_the_reply_is_missed() {
    each(|path, tell, (n, (state, note, _))| {
        let (hub, server, summary) = summing(&format!("ending-missed-{path}-{n}"));
        tell(&hub, &server, reported(state, note));
        hub.finish_summaries();
        let why = told(summary).unwrap_err();
        let ended = why.contains("ended without a summary");
        assert!(ended, "{path}: {state} {note:?}: {why}");
    });
}

#[test]
fn a_tool_still_running_in_the_summary_turn_does_not_end_it() {
    for (path, tell) in PATHS {
        let (hub, server, summary) = summing(&format!("ending-tool-{path}"));
        tell(&hub, &server, reported("running", Some("cat notes.md")));
        hub.finish_summaries();
        reply(&server, "Book the hotel", "end_turn");
        live(&hub, &server, reported("done", Some("end_turn")));
        assert_eq!(told(summary).unwrap(), "Book the hotel", "{path}");
    }
}

#[test]
fn a_process_that_outlives_a_summary_whose_reply_is_missed_holds_no_message_back() {
    for (path, tell) in PATHS {
        let (hub, server, summary) = summing(&format!("ending-queued-{path}"));
        hub.queue("t", "Next request", "q1", &[], None).unwrap();
        let sends = calls(&server, Method::Send);
        tell(&hub, &server, reported("running", Some(LEFT)));
        assert!(told(summary).is_err(), "{path}");
        assert_eq!(hub.thread("t").unwrap().1.state, "done", "{path}");
        hub.watch(now());
        assert_eq!(hub.thread("t").unwrap().0.queue, [], "{path}");
        assert_eq!(calls(&server, Method::Send), sends + 1, "{path}");
    }
}
