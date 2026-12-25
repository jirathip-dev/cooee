use super::*;

#[test]
fn the_mic_becomes_send_while_there_is_text_or_files() {
    let mut c = Composer::default();
    assert!(c.is_empty());
    c.insert("  ");
    assert!(c.is_empty());
    c.attach(AttachedFile {
        name: "a.txt".into(),
        data: b"hi".to_vec(),
    });
    assert!(!c.is_empty());
    c.remove_file(0);
    assert!(c.is_empty());
    c.insert("hi");
    assert!(!c.is_empty());
    assert_eq!(Composer::placeholder("Analyst"), "Message Analyst");
}

#[test]
fn return_sends_trimmed_text_and_clears_and_shift_return_is_a_line() {
    let mut c = Composer::default();
    assert_eq!(c.submit(), None);
    c.insert("one");
    c.insert("\r");
    c.insert("two ");
    assert_eq!(c.text(), "one\ntwo ");
    c.backspace();
    assert_eq!(
        c.submit(),
        Some(Sent::Text {
            text: "one\ntwo".into(),
            files: vec![]
        })
    );
    assert_eq!(c.text(), "");
}

#[test]
fn submitting_from_pick_a_chat_keeps_draft_and_files_intact() {
    let file = AttachedFile {
        name: "notes.md".into(),
        data: b"# hi".to_vec(),
    };
    let mut c = Composer::default();
    c.insert("don't lose this");
    c.attach(file.clone());
    assert_eq!(c.submit_for(Target::Nobody), SubmitOutcome::NoTarget);
    assert_eq!((c.text(), c.files().len()), ("don't lose this", 1));

    assert_eq!(
        c.submit_for(Target::New),
        SubmitOutcome::Send(Sent::Text {
            text: "don't lose this".into(),
            files: vec![file.clone()],
        })
    );
    assert_eq!((c.text(), c.files()), ("", [].as_slice()));
    c.give_back(back("b", 2, "don't lose this", vec![file]));
    assert_eq!((c.text(), c.files().len()), ("don't lose this", 1));
    c.give_back(back("a", 1, "sent first", Vec::new()));
    assert_eq!(c.text(), "sent first\ndon't lose this");
    assert_eq!(c.files().len(), 1);
}

#[test]
fn slash_model_is_parsed_as_a_command_not_chat_text() {
    let mut bare = Composer::default();
    bare.insert("/model");
    assert_eq!(bare.submit_for(Target::Nobody), SubmitOutcome::NoTarget);
    assert_eq!(bare.text(), "/model");
    assert_eq!(
        bare.submit_for(Target::Chat),
        SubmitOutcome::Send(Sent::Model(None))
    );

    let mut picked = Composer::default();
    picked.insert("/model gpt-5.5");
    assert_eq!(
        picked.submit_for(Target::Chat),
        SubmitOutcome::Send(Sent::Model(Some("gpt-5.5".into())))
    );

    let mut reset = Composer::default();
    reset.insert("/model default");
    assert_eq!(
        reset.submit_for(Target::Chat),
        SubmitOutcome::Send(Sent::Model(Some(String::new())))
    );
}

#[test]
fn a_slash_filters_the_commands_and_new_works_without_open_chat() {
    let mut c = Composer::default();
    c.insert("/");
    assert_eq!(c.commands(Target::Chat).len(), 3);
    c.insert("m");
    let found = c.commands(Target::Chat);
    assert_eq!(found.iter().map(|c| c.name).collect::<Vec<_>>(), ["/model"]);
    c.pick(&found[0]);
    assert_eq!((c.text(), c.commands(Target::Chat).len()), ("/model ", 0));

    let mut new_cmd = Composer::default();
    new_cmd.insert("/new");
    assert_eq!(
        new_cmd.submit_for(Target::Nobody),
        SubmitOutcome::Send(Sent::Command("/new"))
    );
    assert_eq!(new_cmd.text(), "");

    let mut stop = Composer::default();
    stop.insert("/stop");
    assert_eq!(stop.submit_for(Target::Nobody), SubmitOutcome::NoTarget);
    assert_eq!(
        stop.submit_for(Target::Chat),
        SubmitOutcome::Send(Sent::Command("/stop"))
    );
}

#[test]
fn a_group_has_no_command_but_stop() {
    let mut c = Composer::default();
    c.insert("/");
    let names: Vec<_> = c.commands(Target::Group).iter().map(|c| c.name).collect();
    assert_eq!(names, ["/stop"]);
    c.insert("model opus");
    let said = Sent::Text {
        text: "/model opus".into(),
        files: vec![],
    };
    assert_eq!(c.submit_for(Target::Group), SubmitOutcome::Send(said));
    c.insert("/stop");
    let stop = SubmitOutcome::Send(Sent::Command("/stop"));
    assert_eq!(c.submit_for(Target::Group), stop);
}

fn back(random_id: &str, order: u64, text: &str, files: Vec<AttachedFile>) -> Returned {
    Returned {
        random_id: random_id.into(),
        order,
        text: text.into(),
        files,
    }
}

#[test]
fn a_returned_message_goes_again_under_its_own_id_only_while_it_is_unchanged() {
    let mut c = Composer::default();
    c.give_back(back("a", 1, "book it", Vec::new()));
    assert!(c.submit().is_some());
    assert_eq!(c.key_for("book it", &[]).as_deref(), Some("a"));
    assert_eq!(c.key_for("book it", &[]), None, "a later message is new");

    c.give_back(back("a", 1, "book it", Vec::new()));
    c.insert(" today");
    assert!(c.submit().is_some());
    assert_eq!(c.key_for("book it today", &[]), None);

    c.give_back(back("a", 1, "ok", Vec::new()));
    c.backspace();
    c.insert("k");
    assert_eq!(c.text(), "ok");
    assert_eq!(c.key_for("ok", &[]), None, "typed anew");
}

#[test]
fn a_returned_message_that_did_arrive_leaves_the_field_and_the_rest_stays() {
    let file = |n: u8| AttachedFile {
        name: "a".into(),
        data: vec![n],
    };
    let mut c = Composer::default();
    c.insert("typed since");
    c.attach(file(3));
    c.give_back(back("b", 2, "second", vec![file(2)]));
    c.give_back(back("a", 1, "first", vec![file(1)]));
    assert_eq!(c.text(), "first\nsecond\ntyped since");
    assert_eq!(c.files(), [file(1), file(2), file(3)]);
    assert!(!c.delivered(|_| false));
    assert!(c.delivered(|id| id == "a"));
    assert_eq!((c.text(), c.files().len()), ("second\ntyped since", 2));
    assert!(c.delivered(|id| id == "b"));
    assert_eq!((c.text(), c.files()), ("typed since", &[file(3)][..]));
    assert!(!c.delivered(|_| true));
}

#[test]
fn a_returned_message_with_only_a_file_leaves_no_empty_line() {
    let file = AttachedFile {
        name: "a".into(),
        data: vec![1],
    };
    let mut c = Composer::default();
    c.insert("typed since");
    c.give_back(back("a", 1, "", vec![file.clone()]));
    assert_eq!((c.text(), c.files().len()), ("typed since", 1));
    c.give_back(back("b", 2, "second", Vec::new()));
    assert_eq!(c.text(), "second\ntyped since");
    assert!(c.delivered(|id| id == "a"));
    assert_eq!((c.text(), c.files().len()), ("second\ntyped since", 0));
}

#[test]
fn a_command_run_over_a_returned_message_ends_its_claim_on_the_id() {
    let model = Target::Chat.commands().find(|c| c.name == "/model");
    let mut c = Composer::default();
    c.give_back(back("a", 1, "/mo", Vec::new()));
    c.pick(&model.expect("the command is offered"));
    assert!(matches!(c.submit(), Some(Sent::Model(_))));
    c.insert("/mo");
    assert_eq!(c.key_for("/mo", &[]), None);
}
