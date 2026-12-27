use serde_json::json;

use super::*;
use crate::Body;

pub(in crate::rules) fn at(folder: &Path) -> Place {
    Place {
        folder: folder.to_path_buf(),
        ..Place::default()
    }
}

fn brief(call: &serde_json::Value) -> (String, bool) {
    let r = Request::of("tool", Some(call));
    let a = r.real(Action::plain(&r.call()));
    let folder = Path::new("/work");
    let asked = Asked::of("q1".into(), &[], &a, folder);
    let Body::Approval { card, .. } = approval(a, asked, &at(folder), &r) else {
        panic!("not an approval");
    };
    let brief = card.request.unwrap().brief;
    (brief.line, brief.whole)
}

#[test]
fn a_brief_says_the_action_its_file_and_its_folder_or_that_it_cant_say_it_all() {
    let file = |kind: &str, paths: &[&str]| {
        let at: Vec<_> = paths.iter().map(|p| json!({ "path": p })).collect();
        brief(&json!({ "title": "a.rs", "kind": kind, "locations": at }))
    };
    let all = |line: &str| (line.to_owned(), true);
    let part = |line: &str| (line.to_owned(), false);
    let one = &["/work/a.rs"][..];
    assert_eq!(file("read", one), all("Read /work/a.rs"));
    assert_eq!(file("edit", one), all("Change /work/a.rs"));
    assert_eq!(file("delete", one), all("Delete /work/a.rs"));
    assert_eq!(file("move", one), part("Move /work/a.rs"), "to where?");
    assert_eq!(file("edit", &["src/a.rs"]), all("Change src/a.rs in /work"));
    let two = &["/work/a.rs", "/work/b.rs"];
    assert_eq!(file("edit", two), part("Change /work/a.rs"));
    assert_eq!(file("edit", &[]), part("Change: a.rs in /work"));
    let same = &["/work/src/a.rs", "src/a.rs"];
    assert_eq!(file("edit", same), all("Change /work/src/a.rs"));
    let run = |input: serde_json::Value| {
        brief(&json!({ "title": "Clean up", "kind": "execute", "rawInput": input }))
    };
    let make = json!({ "command": "make 'a.rs'", "path": "/work/a.rs" });
    assert_eq!(run(make), all("Run make 'a.rs' in /work"));
    let there = json!({ "command": "make", "cwd": "/elsewhere" });
    assert_eq!(run(there), all("Run make in /elsewhere"));
    let there = json!({ "command": "make", "workdir": "../b" });
    assert_eq!(run(there), part("Run make in /b"));
    let two = json!({ "command": "make", "cwd": "/work", "workdir": "/b" });
    assert_eq!(run(two), part("Run make in /work"), "which one?");
    let named = json!({ "command": "ls /elsewhere", "cwd": "/elsewhere" });
    assert_eq!(run(named), all("Run ls /elsewhere in /elsewhere"));
    let wider = json!({ "command": "make", "permissions": { "network": true } });
    assert_eq!(run(wider), part("Run make in /work"));
    assert_eq!(run(json!({})), part("Run Clean up in /work"));
    let page =
        json!({ "title": "Look", "kind": "fetch", "rawInput": { "url": "https://sec.gov/a" } });
    assert_eq!(brief(&page), all("Open https://sec.gov/a"));
    let search = json!({ "title": "key", "kind": "search", "locations": [{ "path": "/work" }] });
    assert_eq!(brief(&search), part("Search /work"));
    assert_eq!(brief(&json!({ "title": "Ready?" })), part("Ready?"));
}

#[test]
fn a_file_name_with_spaces_never_stands_for_another_file() {
    let edit = |title: &str, paths: &[&str]| {
        let at: Vec<_> = paths.iter().map(|p| json!({ "path": p })).collect();
        brief(&json!({ "title": title, "kind": "edit", "locations": at }))
    };
    let shows = |whole| ("Change /work/a b".to_owned(), whole);
    assert_eq!(edit("Edit", &["/work/a b"]), shows(true));
    assert_eq!(edit("Edit", &["/work/a b", "/work/a"]), shows(false));
    assert_eq!(edit("Edit", &["/work/a b", "b"]), shows(false));
    let input =
        json!({ "title": "/work/a b", "kind": "edit", "rawInput": { "file_path": "/work/a" } });
    let (line, whole) = brief(&input);
    assert_eq!((line.as_str(), whole), ("Change: /work/a b", false));
    let changes = json!({ "title": "Edit", "kind": "edit", "locations": [{ "path": "/work/a b" }],
        "rawInput": { "changes": { "/work/a b": {}, "/work/a": {} } } });
    assert_eq!(brief(&changes), shows(false));
}

fn run(input: &serde_json::Value) -> bool {
    brief(&json!({ "title": "Do it", "kind": "execute", "rawInput": input })).1
}

#[test]
fn a_command_that_asks_to_leave_its_sandbox_or_says_what_nobody_reads_is_never_whole() {
    for more in [
        json!({}),
        json!({ "sandbox_permissions": null, "timeout": 5, "description": "build it" }),
        json!({ "cwd": "/work", "justification": "to build it" }),
    ] {
        assert!(run(&with_make(&more)), "{more}");
    }
    for more in [
        json!({ "sandbox_permissions": "require_escalated" }),
        json!({ "sandbox_permissions": "with_additional_permissions" }),
        json!({ "with_escalated_permissions": true }),
        json!({ "dangerouslyDisableSandbox": true }),
        json!({ "some_new_privilege": true }),
        json!({ "sandbox": false }),
        json!({ "run_in_background": true }),
        json!({ "env": { "PATH": "/tmp" } }),
        json!({ "args": "install" }),
        json!({ "cmd": "rm -rf src" }),
        json!({ "path": { "of": "/work/b" } }),
    ] {
        assert!(!run(&with_make(&more)), "{more}");
    }
}

fn with_make(more: &serde_json::Value) -> serde_json::Value {
    let mut input = json!({ "command": "make" });
    let more = more.as_object().unwrap().clone();
    input.as_object_mut().unwrap().extend(more);
    input
}

#[test]
fn a_commands_target_is_one_of_its_words_as_the_shell_reads_them() {
    let whole =
        |command: serde_json::Value, path: &str| run(&json!({ "command": command, "path": path }));
    for (command, path) in [
        (json!(["cat", "a b"]), "/work/a b"),
        (json!("cat 'a b'"), "/work/a b"),
        (json!("cat a\\ b"), "/work/a b"),
        (json!("cat a b"), "/work/b"),
        (json!("cat /work/b | head"), "b"),
        (json!("cd src && cat /work/b"), "/work/b"),
        (json!(["bash", "-lc", "cat b"]), "/work/b"),
    ] {
        assert!(whole(command.clone(), path), "{command} {path}");
    }
    for (command, path) in [
        (json!(["cat", "a b"]), "/work/b"),
        (json!(["cat", "a b"]), "/work/a"),
        (json!("cat 'a b'"), "/work/b"),
        (json!("cat \"a b\""), "/work/b"),
        (json!("cat a\\ b"), "/work/b"),
        (json!("cat a # b"), "/work/b"),
        (json!("cd src && cat b"), "/work/b"),
        (json!(["cat", "~/b"]), "~/b"),
    ] {
        assert!(!whole(command.clone(), path), "{command} {path}");
    }
}

#[test]
fn a_file_or_a_page_with_more_to_it_than_its_name_is_never_whole() {
    let call = |kind: &str, input: serde_json::Value| {
        brief(&json!({ "title": "https://a.example", "kind": kind,
            "locations": if kind == "fetch" { json!([]) } else { json!([{ "path": "/work/a.rs" }]) },
            "rawInput": input }))
        .1
    };
    let page = "https://sec.gov/a";
    assert!(call(
        "read",
        json!({ "file_path": "/work/a.rs", "limit": 9 })
    ));
    assert!(!call("read", json!({ "command": "cat a.rs; rm b.rs" })));
    assert!(call(
        "edit",
        json!({ "file_path": "a.rs", "old_string": "a", "new_string": "b" })
    ));
    assert!(!call("edit", json!({ "grantRoot": "/" })));
    assert!(!call(
        "edit",
        json!({ "changes": { "a.rs": { "move_path": "/b" } } })
    ));
    assert!(!call(
        "edit",
        json!({ "file_path": "a.rs", "workdir": "/b" })
    ));
    assert!(call("fetch", json!({ "url": page, "prompt": "the date" })));
    assert!(!call("fetch", json!({ "url": page, "method": "POST" })));
    assert!(!call("fetch", json!({})), "only its title names a page");
}
