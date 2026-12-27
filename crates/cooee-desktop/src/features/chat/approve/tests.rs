use cooee_proto::action::Action;
use cooee_proto::rules::{Asked as Harness, Place, Request, approval};
use cooee_proto::{Item, api::codec};
use serde_json::{Value, json};

use super::*;

fn said(title: &str, sentence: Option<&str>, option: [&str; 3]) -> String {
    said_of(title, &[], sentence, option)
}

fn said_of(
    title: &str,
    paths: &[&str],
    sentence: Option<&str>,
    [id, name, kind]: [&str; 3],
) -> String {
    let card = serde_json::json!({ "kind": "approval", "item": 4, "title": title, "subject": title,
        "options": [{ "id": id, "name": name, "kind": kind }], "outside": true, "paths": paths,
        "persona": sentence.map(|s| serde_json::json!({ "sentence": s })) });
    said_by(card)
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_that_needs_a_passkey_is_not_sent_without_one() {
    let server = cooee_ffi::models::Server {
        url: "http://127.0.0.1:1".into(),
        token: None,
    };
    let client = CooeeClient::new(server, "Mac".into(), 1).unwrap();
    let unasked = async || panic!("Touch ID was asked for");
    let allow = || ("allow".to_owned(), None);
    let none = async || Ok(None);
    let sent = send_answer(&client, ("t", 4), allow(), none, Some(unasked)).await;
    assert_eq!(sent, Err(Refused::NoPasskey));
    let unread = async || panic!("the passkey was read");
    let plain = None::<fn() -> std::future::Ready<Proof>>;
    let sent = send_answer(&client, ("t", 4), allow(), unread, plain).await;
    assert!(matches!(sent, Err(Refused::Unsent(_))), "{sent:?}");
}

const ONCE: [&str; 3] = ["allow", "Allow", "allow_once"];

#[test]
fn touch_id_names_the_ask_and_what_the_bot_wants() {
    let wants = Some("Wants to change hosts in /etc.");
    assert_eq!(
        said_of("/etc/hosts", &["/etc/hosts"], wants, ONCE),
        "allow “/etc/hosts” this once. This is outside its own space. Wants to change hosts in /etc"
    );
    let own = ["approve", "approve", ""];
    assert_eq!(
        said("add a server", None, own),
        "allow “add a server”. This is outside its own space"
    );
    assert_eq!(
        said(" ", None, own),
        "allow what the bot asks for. This is outside its own space"
    );
}

fn said_by(card: serde_json::Value) -> String {
    let card: ChatCard = serde_json::from_value(card).unwrap();
    let ask = card.ask().unwrap();
    reason(&card, ask, &ask.options[0])
}

fn carded(kind: &str, title: &str, more: &serde_json::Value) -> String {
    let mut card = serde_json::json!({ "kind": kind, "item": 4, "title": title,
        "options": [{ "id": "approve", "name": "approve", "kind": "" }] });
    let more = more.as_object().unwrap().clone();
    card.as_object_mut().unwrap().extend(more);
    said_by(card)
}

#[test]
fn touch_id_tells_apart_commands_that_differ_only_in_hidden_text() {
    let once = |title| said(title, None, ONCE);
    let next = once("printf '%s' \\\nnext");
    let spaced = once("printf '%s' \\ \nnext");
    assert!(
        next.starts_with(r"allow “printf '%s' \ ⏎ next” this once"),
        "{next}"
    );
    assert!(
        spaced.starts_with(r"allow “printf '%s' \␣ ⏎ next” this once"),
        "{spaced}"
    );
    assert_ne!(once("printf 'a\n\nb'"), once("printf 'a\nb'"));
    assert_ne!(once("ls /tmp/a\u{feff}"), once("ls /tmp/a"));
}

#[test]
fn touch_id_shows_the_exact_command_or_change_of_every_card() {
    let run = serde_json::json!({ "command": "rm -r build \\ \n  ..", "folder": "~/code",
        "why": "The build is stale.", "paths": ["/etc/a", "/b/.."] });
    assert_eq!(
        carded("run", "Clean up", &run),
        "allow “Clean up”. It runs “rm -r build \\␣ ⏎ ␣␣..”. In “~/code”. \
         It touches “/etc/a”, “/b/..”. The build is stale"
    );
    let config = serde_json::json!({ "diff": "-a = 1\n+a = 2 " });
    assert_eq!(
        carded("config", "Change the settings", &config),
        "allow “Change the settings”. It changes “-a = 1 ⏎ +a = 2␣”"
    );
    let server = serde_json::json!({ "detail": "tool --root .." });
    assert_eq!(
        carded("proposal", "add MCP server files", &server),
        "allow “add MCP server files”. The details are “tool --root ..”"
    );
    let change = serde_json::json!({ "subject": "turn on MCP server x", "outside": false,
        "detail": "-enabled = false\n+enabled = true\ntool ." });
    assert_eq!(
        carded("approval", "turn on MCP server x", &change),
        "allow “turn on MCP server x”. \
         The details are “-enabled = false ⏎ +enabled = true ⏎ tool .”"
    );
    let secret = serde_json::json!({ "name": "FLIGHTS_KEY" });
    assert_eq!(
        carded("secret", "Save a key", &secret),
        "allow “Save a key”. The details are “FLIGHTS_KEY”. \
         It goes to the app only, never to the bot"
    );
    let long = serde_json::json!({ "command": "x".repeat(300) });
    let long = carded("run", "Go", &long);
    assert!(long.ends_with("x” (240 of 300 characters shown)"), "{long}");
}

#[test]
fn touch_id_says_a_command_leaves_the_bots_space_and_where_it_goes() {
    let wants = Some("Wants to run a command that reaches outside its space: tidy.\nThen rest.");
    assert_eq!(
        said_of("make clean", &["/etc", "/space/a"], wants, ONCE),
        "allow “make clean” this once. This is outside its own space. It touches “/etc”, “/space/a”. \
         Wants to run a command that reaches outside its space: tidy. ⏎ Then rest"
    );
    let many: Vec<String> = (0..99).map(|n| format!("/etc/{n}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let said = said_of("make", &many, None, ONCE);
    assert!(said.contains("It touches “/etc/0”, “"), "{said}");
    assert!(
        said.ends_with("/etc/98” (240 of 781 characters shown)"),
        "{said}"
    );
}

#[test]
fn touch_id_says_when_a_yes_lasts_and_all_it_covers() {
    let wants = Some("Wants to change hosts in /etc.");
    let always = |name| ["always", name, "allow_always"];
    assert_eq!(
        said(
            "/etc/hosts",
            wants,
            always("Always allow editing any file in /etc")
        ),
        "always allow editing any file in /etc. It now asks for “/etc/hosts”. This is outside its own space. Wants to change hosts in /etc"
    );
    let kept = "Allow and don’t ask again (“Yes, for\nmake”)";
    assert_eq!(
        said("make a", None, ["allow", kept, "allow_always"]),
        "allow and don’t ask again (“Yes, for ⏎ make”). It now asks for “make a”. This is outside its own space"
    );
    assert_eq!(
        said("make a", None, ["allow", "Allow (“maybe”)", ""]),
        "allow (“maybe”). It now asks for “make a”. This is outside its own space"
    );
    let long = format!("Always allow running {} in /code/cooee", "x".repeat(400));
    let long = said("make", None, always(&long));
    assert!(long.starts_with("always allow running x"), "{long}");
    assert!(
        long.contains("x in /code/cooee (240 of 436 characters shown). It now"),
        "{long}"
    );
    assert!(long.contains("x…x") && long.chars().count() < 400, "{long}");
}

fn requested(call: &Value) -> (ChatCard, String) {
    let request = Request::of("tool", Some(call));
    let action = request.real(Action::plain(&request.call()));
    let option = |id: &str, kind: &str| ApprovalOption {
        id: id.to_owned(),
        name: id.to_owned(),
        kind: kind.to_owned(),
    };
    let offered = [option("once", "allow_once"), option("no", "reject_once")];
    let place = Place {
        folder: "/work".into(),
        ..Place::default()
    };
    let asked = Harness::of("q1".to_owned(), &offered, &action, &place.folder);
    let item = Item {
        id: 4,
        at: 1,
        seq: 0,
        speaker: String::new(),
        reactions: Vec::new(),
        body: approval(action, asked, &place, &request),
    };
    let sent = serde_json::to_vec(&item).unwrap();
    let item: Item = codec::decode(&sent).unwrap();
    let card = ChatCard::asked(&item).unwrap();
    let ask = card.ask().unwrap();
    let said = reason(&card, ask, &ask.options[0]);
    (card, said)
}

#[test]
fn touch_id_says_the_folder_a_command_really_runs_in() {
    let run = |input: Value| {
        requested(
            &json!({ "toolCallId": "r1", "title": "make", "kind": "execute", "rawInput": input }),
        )
    };
    for key in ["cwd", "workdir"] {
        let (card, said) = run(json!({ "command": "make", key: "/elsewhere" }));
        assert_eq!(card.ask().unwrap().face_id, ["allow", "always"], "{key}");
        assert_eq!(
            said,
            "allow “make” this once. This is outside its own space. It touches “/elsewhere”. \
             Wants to run a command that reaches outside its space. In “/elsewhere”",
            "{key}"
        );
        let (card, said) = run(json!({ "command": "make", key: "/work/sub" }));
        assert!(!card.face_id(), "{key}");
        assert!(
            said.ends_with("run a command in its space. In “/work/sub”"),
            "{said}"
        );
    }
    let (card, said) = run(json!({ "command": "make" }));
    assert!(!card.face_id() && said.ends_with("In “/work”"), "{said}");
}

#[test]
fn touch_id_tells_a_deletion_and_a_move_from_a_change() {
    let said = |kind: &str, paths: &[&str]| {
        let at: Vec<Value> = paths.iter().map(|p| json!({ "path": p })).collect();
        let call = json!({ "toolCallId": "e1", "title": "file", "kind": kind, "locations": at });
        let (card, said) = requested(&call);
        assert_eq!(card.ask().unwrap().face_id, ["allow", "always"], "{kind}");
        said
    };
    let file = &["/elsewhere/file"][..];
    for (kind, does) in [("edit", "change"), ("delete", "delete"), ("move", "move")] {
        assert_eq!(
            said(kind, file),
            format!(
                "allow “/elsewhere/file” this once. This is outside its own space. \
                 Wants to {does} file in /elsewhere. In “/work”"
            )
        );
    }
    let moved = said("move", &["/work/a.rs", "/elsewhere/b.rs"]);
    assert!(
        moved.contains(
            "It touches “/work/a.rs”, “/elsewhere/b.rs”. \
             Wants to move a.rs, reaching outside its space"
        ),
        "{moved}"
    );
}
