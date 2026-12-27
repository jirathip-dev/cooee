use cooee_proto::api::AlertAsk;

use super::*;

const NOW: Duration = Duration::from_secs(100);
const BUSY: Duration = Duration::from_secs(3);

fn alert(tag: &str) -> Alert {
    Alert {
        tag: tag.to_owned(),
        thread: tag.to_owned(),
        title: "Chief needs you".to_owned(),
        body: "Use your Mini?".to_owned(),
        waits: true,
        ask: Some(AlertAsk {
            thread: "session".to_owned(),
            item: 7,
            allow: AlertAnswer {
                option: "once".to_owned(),
                face_id: true,
            },
            deny: AlertAnswer {
                option: "no".to_owned(),
                face_id: false,
            },
        }),
    }
}

fn card(item: u64) -> Alert {
    let mut card = alert("t1");
    card.tag = Alert::card_tag("t1", "session", item);
    if let Some(ask) = &mut card.ask {
        ask.item = item;
    }
    card
}

fn working() -> Notices {
    Notices {
        permission: Permission::Allowed,
        ..Notices::default()
    }
}

const fn at_mac(idle: Duration, locked: bool) -> Presence {
    Presence { idle, locked }
}

const NEVER: fn(&str) -> Option<bool> = |_| Some(false);

#[test]
fn an_alert_shows_unless_its_chat_is_in_front() {
    let mut n = working();
    assert!(!n.takes(&alert("t1"), Some("t1")));
    assert!(n.takes(&alert("t1"), Some("t2")));
    assert!(n.takes(&alert("t1"), None));
    n.permission = Permission::Blocked;
    assert!(!n.takes(&alert("t1"), None));
}

#[test]
fn a_chat_left_in_front_of_nobody_still_gets_its_alerts() {
    let reads = |idle, locked| at_mac(idle, locked).reads(Some("t1"));
    assert_eq!(reads(BUSY, false), Some("t1"));
    assert_eq!(at_mac(BUSY, false).reads(None), None);
    for (idle, locked) in [(AWAY, false), (Duration::MAX, false), (BUSY, true)] {
        let mut n = working();
        assert_eq!(reads(idle, locked), None);
        assert!(n.takes(&alert("t1"), reads(idle, locked)));
    }
    let mut n = working();
    assert!(!n.takes(&alert("t1"), reads(BUSY, false)));
}

#[test]
fn a_click_opens_the_chat_and_a_button_answers_the_bots_own_session() {
    let mut n = working();
    n.keep(alert("t1"));
    assert_eq!(n.clicked("t1", None, NEVER), Click::Open("t1".to_owned()));
    let answered = |button: &str| {
        let mut n = working();
        n.keep(alert("t1"));
        match n.clicked("t1", Some(button), NEVER) {
            Click::Answer(a) => Some((a.thread, a.item, a.give.option, a.give.face_id)),
            Click::Open(_) | Click::Later(_) | Click::Front => None,
        }
    };
    let to = |option: &str, face| Some(("session".to_owned(), 7, option.to_owned(), face));
    assert_eq!(answered(ALLOW), to("once", true));
    assert_eq!(answered(DENY), to("no", false));
    assert_eq!(answered("always"), None);
}

#[test]
fn a_click_from_before_the_app_opened_still_finds_its_chat() {
    let mut n = working();
    let known = |id: &str| Some(id == "t1");
    let old = |n: &mut Notices, tag| n.clicked(tag, Some(ALLOW), known);
    assert_eq!(old(&mut n, "t1"), Click::Open("t1".to_owned()));
    assert_eq!(old(&mut n, "gone"), Click::Front);
    let news = Alert {
        thread: String::new(),
        ask: None,
        ..alert("shed")
    };
    n.keep(news);
    assert_eq!(n.clicked("shed", None, NEVER), Click::Front);
}

#[test]
fn an_answer_that_fails_says_why_and_leads_to_the_chat() {
    let mut n = working();
    n.keep(alert("t1"));
    let Click::Answer(answer) = n.clicked("t1", Some(DENY), NEVER) else {
        return assert!(n.any(), "no answer");
    };
    assert_eq!(answer.reason(), "deny “Use your Mini?”");
    let allowed = Answer {
        allows: true,
        ..(*answer).clone()
    };
    assert_eq!(allowed.reason(), "allow “Use your Mini?” this once");
    let mut spaced = allowed;
    spaced.alert.body = "Run ls  a\u{a0} in ~/b".to_owned();
    assert_eq!(
        spaced.reason(),
        "allow “Run ls␣␣a⟨U+00A0⟩␣in ~/b” this once"
    );
    let missed = answer.missed("The server is offline.");
    assert_eq!(missed.title, "Not sent");
    assert_eq!(
        missed.body,
        "The server is offline. Click to answer in the chat."
    );
    n.keep(missed);
    let again = n.clicked("t1", Some(DENY), NEVER);
    assert_eq!(again, Click::Open("t1".to_owned()));
}

#[test]
fn a_notification_goes_once_its_chat_is_seen_or_its_ask_is_answered() {
    let mut n = working();
    n.keep(alert("t1"));
    n.keep(alert("t2"));
    n.keep(Alert {
        waits: false,
        ..alert("t3")
    });
    let none: Vec<String> = Vec::new();
    let early = |_: &str| Some(Lane::Working);
    assert_eq!(n.answered(early), none, "home hasn't heard of the ask yet");
    assert_eq!(n.answered(|_| Some(Lane::Needs)), none);
    let one = |id: &str| (id == "t2").then_some(Lane::Needs);
    assert_eq!(n.answered(one), ["t1"]);
    assert_eq!(n.seen("t2"), ["t2"]);
    assert_eq!(n.leave(), ["t3"]);
    assert!(!n.any());
}

#[test]
fn the_server_hears_that_the_owner_is_here_only_while_they_use_a_mac_that_shows_alerts() {
    let mut n = working();
    let secs = Duration::from_secs;
    let claim =
        |n: &mut Notices, at, idle, locked| n.claim(NOW + secs(at), None, at_mac(idle, locked));
    let here = Some(Owner::Here(Here {
        alerts: true,
        chat: None,
        idle: 3000,
    }));
    let left = Some(Owner::Left);
    assert_eq!(claim(&mut n, 0, BUSY, false), here);
    assert_eq!(claim(&mut n, 1, BUSY, false), None);
    assert_eq!(claim(&mut n, 8, BUSY, false), here);
    assert_eq!(claim(&mut n, 9, BUSY, true), left, "locked");
    assert_eq!(claim(&mut n, 10, BUSY, true), None);
    assert_eq!(claim(&mut n, 11, BUSY, false), here);
    assert_eq!(claim(&mut n, 12, AWAY, false), left, "idle");
    assert_eq!(claim(&mut n, 13, BUSY, false), here);
    n.permission = Permission::Blocked;
    assert_eq!(claim(&mut n, 14, BUSY, false), left);
    assert_eq!(claim(&mut n, 15, BUSY, false), None);
}

#[test]
fn the_page_says_what_keeps_them_away_while_they_are_on() -> io::Result<()> {
    let dir = std::env::temp_dir().join(format!("cooee-notices-{}", std::process::id()));
    let mut n = Notices::load(&dir);
    assert!(n.on(), "on until turned off");
    let title = |n: &Notices| n.problem().map(|(title, _)| title);
    assert_eq!(title(&n), None);
    n.too_old = true;
    assert_eq!(title(&n), Some("Your server can’t send them yet"));
    n.permission = Permission::Unasked;
    n.too_old = false;
    assert_eq!(title(&n), None, "macOS asks the owner itself");
    n.permission = Permission::Unavailable;
    assert_eq!(title(&n), Some("They don’t work in this copy"));
    n.permission = Permission::Blocked;
    assert_eq!(title(&n), Some("macOS is blocking them"));
    n.turn(false, &dir)?;
    assert_eq!(title(&n), None);
    assert!(!Notices::load(&dir).on());
    n.turn(true, &dir)?;
    assert!(Notices::load(&dir).on());
    std::fs::remove_dir_all(dir)
}

#[test]
fn the_server_hears_which_chat_is_in_front_even_with_notifications_off() {
    let mut n = working();
    n.permission = Permission::Blocked;
    let mut claim = |at, chat: Option<&str>, idle| {
        let chat = chat.map(str::to_owned);
        n.claim(NOW + Duration::from_secs(at), chat, at_mac(idle, false))
    };
    let on = |chat: &str| {
        Some(Owner::Here(Here {
            alerts: false,
            chat: Some(chat.to_owned()),
            idle: 3000,
        }))
    };
    assert_eq!(claim(0, Some("t1"), BUSY), on("t1"));
    assert_eq!(claim(1, Some("t1"), BUSY), None);
    assert_eq!(claim(2, Some("t2"), BUSY), on("t2"), "at once");
    assert_eq!(
        claim(3, Some("t2"), AWAY),
        Some(Owner::Left),
        "nobody is there"
    );
    assert_eq!(claim(4, None, BUSY), None);
}

#[test]
fn a_click_answers_only_the_card_it_was_on() {
    let mut n = working();
    let (first, second) = (card(7), card(8));
    n.keep(first.clone());
    n.keep(second.clone());
    let on = |n: &mut Notices, tag: &str| match n.clicked(tag, Some(ALLOW), |_| Some(true)) {
        Click::Answer(a) => Ok(a),
        other => Err(other),
    };
    let answer = on(&mut n, &first.tag).unwrap();
    assert_eq!(answer.item, 7, "a newer card never takes its place");
    assert!(n.waits(&answer));
    n.over(&first.tag);
    assert!(!n.waits(&answer), "it was answered during Touch ID");
    assert!(!n.given(&answer), "and doesn't come back");
    n.over(&second.tag);
    let late = on(&mut n, &second.tag).unwrap_err();
    assert_eq!(late, Click::Open("t1".to_owned()));
}

#[test]
fn a_click_that_opens_the_app_waits_for_the_chats_to_load() {
    let mut n = working();
    let tag = card(7).tag;
    let click = |n: &mut Notices| n.clicked(&tag, None, |_| None);
    assert_eq!(click(&mut n), Click::Later("t1".to_owned()));
    let known = |id: &str| id == "t1";
    n.open_later("t1".to_owned(), 1);
    assert_eq!(n.due(1, known), Some("t1".to_owned()));
    assert_eq!(n.due(1, known), None, "once");
    n.open_later("t1".to_owned(), 1);
    assert_eq!(n.due(2, known), None, "the owner opened another chat");
    n.open_later("gone".to_owned(), 3);
    assert_eq!(n.due(3, known), None);
    n.open_later("t1".to_owned(), 3);
    n.leave();
    assert_eq!(n.due(3, known), None, "another server");
}

#[test]
fn a_refused_answer_says_why_whatever_the_stream_said_first() {
    let clicked = || {
        let mut n = working();
        n.keep(card(7));
        let Click::Answer(answer) = n.clicked(&card(7).tag, Some(ALLOW), NEVER) else {
            return None;
        };
        n.sent(&answer);
        Some((n, answer))
    };
    let (mut n, answer) = clicked().unwrap();
    assert!(!n.takes(&card(7), None), "the ask reopened: it's this one");
    n.over(&answer.alert.tag);
    assert!(n.given(&answer), "the refusal still has its say");
    n.keep(answer.missed("shed is down"));
    assert!(!n.takes(&card(7), None), "the ask reopened after the error");
    assert!(n.takes(&card(8), None), "another ask");
    let (mut n, answer) = clicked().unwrap();
    assert!(n.given(&answer), "sent");
    n.over(&answer.alert.tag);
    assert!(!n.any() && !n.waits(&answer));
}
