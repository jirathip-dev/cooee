use super::*;
use crate::Summary;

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

fn tokens(name: &str) -> Tokens {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-activity-{name}-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    Tokens::new(&dir)
}

#[test]
fn activity_tokens_are_kept_one_per_device_and_kind_and_a_bad_one_is_refused() {
    let push = tokens("kept");
    let tok = |c: &str| c.repeat(64);
    let sandbox = Some(crate::ApnsEnv::Sandbox);
    push.register(("a", &tok("A")), None, (None, None)).unwrap();
    push.register(("a", &tok("b")), Some("x".into()), (sandbox, None))
        .unwrap();
    push.register(("a", &tok("c")), Some("y".into()), (None, None))
        .unwrap();
    push.register(("b", &tok("d")), None, (None, sandbox))
        .unwrap();
    let bad = push
        .register(("a", "not hex"), None, (None, None))
        .unwrap_err();
    assert_eq!(bad.kind(), std::io::ErrorKind::InvalidInput);
    let kept: Vec<(String, String, Option<String>)> = push
        .all()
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
    assert_eq!(push.all()[2].env, crate::ApnsEnv::Sandbox, "the default");
}

#[test]
fn a_start_goes_to_the_push_to_start_token_and_an_end_to_the_update_token_which_it_drops() {
    let push = tokens("send");
    let (start, update) = ("a".repeat(64), "b".repeat(64));
    push.register(("d1", &start), None, (None, None)).unwrap();
    push.register(("unpaired", &"c".repeat(64)), None, (None, None))
        .unwrap();
    push.register(("d1", &update), Some("act".into()), (None, None))
        .unwrap();
    let paired = ["d1".to_owned()];
    let to = |e| -> Vec<String> { push.to(e, &paired).into_iter().map(|t| t.token).collect() };
    assert_eq!(to(Event::Start), std::slice::from_ref(&start));
    assert_eq!(to(Event::End), std::slice::from_ref(&update));
    let shown = rank(&[row("r", "working"), row("s", "working")], |_| 5).unwrap();
    let body = aps(Event::Start, &shown, 100);
    let a = &body["aps"];
    assert_eq!(
        (&a["event"], &a["attributes-type"]),
        (&"start".into(), &"CooeeActivity".into())
    );
    assert_eq!(a["content-state"]["more"], "+1 running");
    assert_eq!(a["alert"]["title"], "r title");
    assert_eq!(aps(Event::End, &shown, 100)["aps"]["dismissal-date"], 1000);
    assert_eq!(aps(Event::Update, &shown, 100)["aps"]["event"], "update");
    push.sent(Event::Update, &[]).unwrap();
    assert_eq!(push.all().len(), 3, "nothing gone, nothing dropped");
    push.sent(Event::End, &[]).unwrap();
    let left: Vec<String> = push.all().into_iter().map(|t| t.token).collect();
    assert_eq!(left, [start.clone(), "c".repeat(64)]);
    push.sent(Event::Update, &[start]).unwrap();
    assert_eq!(push.all().len(), 1, "a gone token is dropped");
}
