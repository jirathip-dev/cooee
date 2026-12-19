use serde_json::json;

// #3 (Wave 3) ports the per-provider tests: execute keys from shed's agent records, and one row per action across providers.
use super::*;

fn call<'a>(kind: Option<&'a str>, locations: &'a [PathBuf], raw: Option<&'a Value>) -> Call<'a> {
    Call {
        title: "The title",
        kind,
        locations,
        raw_input: raw,
        execute: None,
    }
}

#[test]
fn acps_kinds_read_as_actions_with_their_subjects() {
    let at = [PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")];
    let run = json!({ "command": ["cargo", "test"] });
    let fetch = json!({ "url": "https://docs.rs/csv" });
    let cases = [
        (call(Some("read"), &at, None), Kind::Read, "src/a.rs"),
        (call(Some("move"), &at, None), Kind::Edit, "src/a.rs"),
        (call(Some("search"), &[], None), Kind::Search, "The title"),
        (
            call(Some("execute"), &[], Some(&run)),
            Kind::Run,
            "cargo test",
        ),
        (
            call(Some("fetch"), &[], Some(&fetch)),
            Kind::Fetch,
            "https://docs.rs/csv",
        ),
        (call(Some("think"), &at, None), Kind::Other, "The title"),
        (call(None, &[], None), Kind::Other, "The title"),
    ];
    for (c, kind, subject) in cases {
        let a = Action::plain(&c);
        assert_eq!((a.kind, a.subject.as_str()), (kind, subject), "{c:?}");
    }
}

#[test]
fn a_row_stored_before_kinds_reads_as_other_with_its_title() {
    let old = json!({ "id": 1, "at": 1, "kind": "tool", "call": "c", "title": "Read a.rs", "status": "completed" });
    let item: crate::Item = serde_json::from_value(old).unwrap();
    let crate::Body::Tool {
        subject, action, ..
    } = item.body
    else {
        panic!("not a tool row")
    };
    assert_eq!((subject.as_str(), action), ("Read a.rs", Kind::Other));
}
