use super::{
    approve::{command, option},
    *,
};
use crate::{Body, shed_proto::ApprovalOption};

const ONCE: (&str, &str) = ("once", "allow_once");
const EVER: (&str, &str) = ("ever", "allow_always");
const NO: (&str, &str) = ("no", "reject_once");
const NEVER: (&str, &str) = ("never", "reject_always");

const RULE: &str = "Always allow running make a.rs in /w";

fn card(offered: &[ApprovalOption]) -> (Vec<ApprovalOption>, Asked) {
    let folder = Path::new("/w");
    let r = command("make a.rs");
    let a = Action::plain(&r.call());
    let asked = Asked::of("q1".into(), offered, &a, folder);
    let Body::Approval { options, card, .. } = approval(a, asked, &at(folder), &r) else {
        panic!("not an approval");
    };
    (options, *card.request.unwrap())
}

fn made(offered: &[(&str, &str)]) -> (Vec<(String, String)>, Asked) {
    let offered: Vec<_> = offered.iter().map(|(id, kind)| option(id, kind)).collect();
    let (options, asked) = card(&offered);
    let shown = options.into_iter().map(|o| (o.name, o.kind)).collect();
    (shown, asked)
}

fn shown(buttons: &[(&str, &str)]) -> Vec<(String, String)> {
    let owned = |(name, kind): &(&str, &str)| ((*name).to_owned(), (*kind).to_owned());
    buttons.iter().map(owned).collect()
}

#[test]
fn a_yes_or_no_the_harness_keeps_says_so_and_no_notification_gives_it() {
    let (allow, deny) = (("Allow", "allow_once"), ("Deny", "reject_once"));
    let always = (RULE, "allow_always");
    let ever = ("Allow and don’t ask again (“ever”)", "allow_always");
    let never = ("Deny and don’t ask again (“never”)", "reject_always");
    for (offered, buttons, answerable) in [
        (&[ONCE, NO][..], &[allow, always, deny][..], true),
        (&[EVER, ONCE, NEVER, NO], &[allow, always, deny], true),
        (&[EVER, NO], &[ever, deny], false),
        (&[ONCE, NEVER], &[allow, always, never], false),
        (&[EVER, NEVER], &[ever, never], false),
    ] {
        let (options, asked) = made(offered);
        assert_eq!(options, shown(buttons), "{offered:?}");
        assert_eq!(asked.answerable(), answerable, "{offered:?}");
    }
}

#[test]
fn a_lasting_yes_is_in_the_harness_s_own_words() {
    let words = "Yes, and don't ask again for commands\nthat start with `make`";
    let named = |name: &str| ApprovalOption {
        name: name.to_owned(),
        ..option("ever", "allow_always")
    };
    let said = "Allow and don’t ask again (“Yes, and don't ask again for commands that start with `make`”)";
    assert_eq!(card(&[named(words)]).0[0].name, said);
    assert_eq!(card(&[named(" ")]).0[0].name, "Allow and don’t ask again");
}

#[test]
fn an_option_of_a_kind_nobody_knows_keeps_its_kind_and_its_words() {
    let (options, asked) = made(&[("allow-x", "other"), NO]);
    let allow = ("Allow (“allow-x”)", "other");
    assert_eq!(options, shown(&[allow, ("Deny", "reject_once")]));
    assert!(!asked.answerable(), "it may last");
}

#[test]
fn a_harness_with_no_yes_gets_no_allow_and_one_with_no_no_gets_no_deny() {
    for (no, button) in [
        (NO, ("Deny", "reject_once")),
        (
            NEVER,
            ("Deny and don’t ask again (“never”)", "reject_always"),
        ),
    ] {
        let (options, asked) = made(&[no]);
        assert_eq!(options, shown(&[button]));
        assert!(!asked.answerable());
        for yes in ["allow", "always"] {
            let none = format!("the agent gave no way to {yes} this");
            assert_eq!(asked.harness(yes), Err(none));
        }
    }
    let deny = Verdict {
        effect: Effect::Deny,
        rule: None,
    };
    for only in [&[ONCE][..], &[ONCE, ("reject-none", "allow_always")]] {
        let (options, asked) = made(only);
        let both = [("Allow", "allow_once"), (RULE, "allow_always")];
        assert_eq!(options, shown(&both));
        assert_eq!((asked.deny.as_str(), asked.answerable()), ("", false));
        assert_eq!(
            asked.harness("deny"),
            Err("the agent gave no way to deny this".to_owned())
        );
        assert_eq!(asked.ruled(&deny), None, "the owner is asked");
    }
    assert_eq!(made(&[]).0, []);
}

#[test]
fn a_card_that_names_no_request_or_is_from_before_is_answered_only_in_the_chat() {
    let (_, asked) = made(&[ONCE, NO]);
    assert!(asked.answerable());
    let mut old = serde_json::to_value(&asked).unwrap();
    old.as_object_mut().unwrap().remove("offered");
    let old: Asked = serde_json::from_value(old).unwrap();
    assert!(!old.answerable(), "a card from before says less");
    assert_eq!(old.harness("allow"), Ok("once"));
    let unnamed = Asked {
        id: String::new(),
        ..asked
    };
    assert!(!unnamed.answerable(), "it could answer another request");
}

#[test]
fn a_rule_answers_only_with_a_one_time_yes_or_a_sure_no_and_else_the_owner_is_asked() {
    let ruled = |effect, offered: &[(&str, &str)]| {
        let (_, asked) = made(offered);
        let verdict = Verdict { effect, rule: None };
        asked.ruled(&verdict).map(str::to_owned)
    };
    let sent = |id: &str| Some(id.to_owned());
    let (allow, deny) = (Effect::Allow, Effect::Deny);
    assert_eq!(ruled(allow, &[EVER, ONCE, NO]), sent("once"));
    assert_eq!(ruled(allow, &[EVER, NO]), None, "it would last");
    assert_eq!(ruled(allow, &[("allow-x", "other"), NO]), None);
    assert_eq!(ruled(allow, &[("allow", "reject_once")]), None);
    assert_eq!(ruled(deny, &[ONCE, NEVER, NO]), sent("no"));
    assert_eq!(ruled(deny, &[ONCE, NEVER]), sent("never"));
    assert_eq!(ruled(deny, &[ONCE, ("reject-x", "other")]), None);
    assert_eq!(ruled(deny, &[("reject", "allow_once")]), None);
    assert_eq!(ruled(Effect::Ask, &[ONCE, NO]), None);
}

#[test]
fn every_agents_word_for_the_folder_it_runs_in_is_kept_on_the_card_and_counts_as_outside() {
    let providers = crate::Providers::new(&crate::provider::defaults());
    let space = Path::new("/w");
    let card = |agent: &str, command: &str, key: &str, runs_in: &str| {
        let input = serde_json::json!({ command: "make", key: runs_in });
        let call = serde_json::json!({ "title": "make", "kind": "execute", "rawInput": input });
        let r = Request::of("tool", Some(&call));
        let a = r.real(providers.action(agent, &r.call()));
        let asked = Asked::of("q1".into(), &[], &a, space);
        let Body::Approval { card, .. } = approval(a, asked, &at(space), &r) else {
            panic!("not an approval");
        };
        card
    };
    for (agent, command, key) in [
        ("claude-acp", "command", "cwd"),
        ("claude-acp", "command", "workdir"),
        ("codex-acp", "command", "cwd"),
        ("codex-acp", "command", "workdir"),
        ("antigravity-acp", "CommandLine", "Cwd"),
        ("nobody-acp", "command", "cwd"),
        ("nobody-acp", "command", "workdir"),
    ] {
        let of = |at: &str| {
            let card = card(agent, command, key, at);
            let rule = card.request.as_ref().unwrap().rule.folder.clone();
            assert_eq!(card.folder.as_deref(), Some("/w"), "its space stays");
            (card.outside(), card.reach.runs_in, rule)
        };
        let named = |at: &str| Some(at.to_owned());
        assert_eq!(
            of("/b"),
            (true, named("/b"), Some("/b".into())),
            "{agent} {key}"
        );
        assert_eq!(
            of("sub"),
            (false, named("/w/sub"), Some("/w/sub".into())),
            "{agent} {key}"
        );
        assert_eq!(of("/w"), (false, None, Some("/w".into())), "{agent} {key}");
    }
}
