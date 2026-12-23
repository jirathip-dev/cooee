use std::{fs, path::Path, sync::Mutex};

use super::*;
use crate::rules::Effect;

#[derive(Default)]
struct Fake {
    mails: Mutex<Vec<Mail>>,
    sent: Mutex<Vec<String>>,
}

impl Backend for Fake {
    fn mails(&self) -> Result<Vec<Mail>, String> {
        Ok(self.mails.lock().unwrap().clone())
    }

    fn open(&self, id: &str) -> Result<String, String> {
        let mut mails = self.mails.lock().unwrap();
        let m = mails.iter_mut().find(|m| m.id == id).ok_or("no such")?;
        m.read = true;
        Ok(m.text.clone())
    }

    fn send(&self, to: &str, _: &str, _: &str) -> Result<(), String> {
        self.sent.lock().unwrap().push(to.to_owned());
        Ok(())
    }
}

fn fake(n: usize) -> Fake {
    let mail = |i: usize| Mail {
        id: format!("m{i}"),
        from: if i.is_multiple_of(2) {
            "ada@shop.example"
        } else {
            "bob@bank.example"
        }
        .to_owned(),
        subject: format!("note {i}"),
        date: format!("2026-11-{:02} 09:00", 1 + i % 3),
        text: "x".repeat(9000),
        ..Mail::default()
    };
    Fake {
        mails: Mutex::new((0..n).rev().map(mail).collect()),
        ..Fake::default()
    }
}

#[test]
fn list_and_search_show_at_most_ten_lines_newest_first_and_list_only_unread() {
    let b = fake(25);
    let listed = list(&b).unwrap();
    let lines: Vec<&str> = listed.lines().collect();
    assert_eq!(lines.len(), LISTED, "{listed}");
    assert!(lines[0].starts_with("[m24] "), "{listed}");
    assert!(lines[9].starts_with("[m15] "), "{listed}");
    read(&b, "m24").unwrap();
    assert!(
        list(&b).unwrap().starts_with("[m23] "),
        "a read mail isn't listed"
    );

    let found = search(&b, "BOB@", "").unwrap();
    assert_eq!(found.lines().count(), LISTED, "{found}");
    assert!(
        found.lines().all(|l| l.contains("bob@bank.example")),
        "{found}"
    );
    let day = search(&b, "ada", "2026-11-01").unwrap();
    let ids: Vec<&str> = day.lines().map(|l| l.split(']').next().unwrap()).collect();
    assert_eq!(ids, ["[m24", "[m18", "[m12", "[m6", "[m0"], "{day}");
    assert!(day.contains("[m24]"), "a search shows read mail too");
    assert_eq!(search(&b, "carol", "").unwrap(), "no mail");
}

#[test]
fn a_read_is_capped_marks_the_mail_read_and_hides_its_code() {
    let b = fake(1);
    let (text, code) = read(&b, "m0").unwrap();
    assert_eq!(text.chars().count(), SHOWN, "{}", text.len());
    assert!(text.starts_with("From: ada@shop.example\nSubject: note 0\n"));
    assert!(text.ends_with("x…"));
    assert_eq!(code, None);
    assert!(b.mails().unwrap()[0].read);
    assert!(read(&b, "m9").unwrap_err().starts_with("NO_MAIL"));

    b.mails.lock().unwrap()[0] = Mail {
        id: "c".to_owned(),
        subject: "Your code: 482913".to_owned(),
        text: "Hi,\nUse verification code 482913 to sign in.\nOrder 55512 ships Monday.\n"
            .to_owned(),
        ..Mail::default()
    };
    assert_eq!(list(&b).unwrap(), "[c]  ·  · Your code: [code]");
    let (text, code) = read(&b, "c").unwrap();
    assert_eq!(code.as_deref(), Some("482913"));
    assert!(!text.contains("482913"), "{text}");
    assert!(
        text.contains("Use verification code [code] to sign in."),
        "{text}"
    );
    assert!(
        text.contains("Order 55512 ships"),
        "a number off a code line stays: {text}"
    );
    assert!(
        text.starts_with("A verification code was in it: have it typed with secret MAIL_CODE"),
        "{text}"
    );
    assert!(b.sent.lock().unwrap().is_empty());
}

#[test]
fn a_code_on_its_own_line_or_under_another_label_is_hidden() {
    for body in [
        "Your verification code is:\n\n482913\nthanks\n",
        "Your OTP is 482913\n",
        "Your sign-in PIN: 482913 expires\n",
    ] {
        let (text, code) = hide(body);
        assert_eq!(code.as_deref(), Some("482913"), "{body}");
        assert!(!text.contains("482913"), "{text}");
    }
    assert_eq!(hide("Shipping 4 items, order 55512\n").1, None);
}

fn hooked(name: &str) -> (std::path::PathBuf, crate::agents::Agent) {
    let data = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mail-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&data).ok();
    fs::create_dir_all(&data).unwrap();
    let persona = crate::agents::Agent {
        id: "ada".to_owned(),
        name: "Ada".to_owned(),
        mail: Some(Inbox {
            on: true,
            address: "ada@example.com".to_owned(),
            hook: "ADA_HOOK".to_owned(),
            ..Inbox::default()
        }),
        ..crate::agents::Agent::default()
    };
    (data, persona)
}

fn no_card(_: (String, String), _: ask::Send) -> Result<(), String> {
    panic!("no card")
}

#[test]
fn a_kept_mail_is_new_once_and_its_read_keeps_its_code_for_the_persona() {
    let (data, persona) = hooked("kept");
    let m = Mail {
        id: "m-1".to_owned(),
        from: "bank@example.com".to_owned(),
        subject: "Sign in".to_owned(),
        text: "Your code is 482913\n".to_owned(),
        attachments: vec![("a.txt".to_owned(), "hello".to_owned())],
        ..Mail::default()
    };
    assert!(keep(&data, "ada", m.clone()).unwrap());
    assert!(!keep(&data, "ada", m).unwrap(), "seen already");
    let codes = Codes::default();
    let ask = |a| answer(&data, &persona, a, &codes, |_| Effect::Allow, no_card);
    assert_eq!(
        ask(MailAsk::default()).unwrap(),
        "[m-1]  · bank@example.com · Sign in"
    );
    let read = MailAsk {
        read: Some("m-1".to_owned()),
        ..MailAsk::default()
    };
    let text = ask(read).unwrap();
    assert!(text.contains("Attachment a.txt:\nhello"), "{text}");
    assert!(!text.contains("482913"), "{text}");
    assert_eq!(codes.take("ada").as_deref(), Some("482913"));
    assert_eq!(codes.take("ada"), None, "a code is taken once");
    assert_eq!(ask(MailAsk::default()).unwrap(), "no mail", "it was read");
}

fn send(to: &str) -> MailAsk {
    MailAsk {
        send: Some(Outgoing {
            to: to.to_owned(),
            subject: "Hi".to_owned(),
            text: "hello".to_owned(),
        }),
        ..MailAsk::default()
    }
}

fn sent(persona: &crate::agents::Agent, data: &Path, to: &str, e: Effect) -> String {
    let rule = |a: &crate::action::Action| {
        assert_eq!(a.subject, format!("mail/{to}"));
        e
    };
    answer(data, persona, send(to), &Codes::default(), rule, no_card).unwrap_err()
}

#[test]
fn a_send_is_denied_or_sent_by_the_rule_and_a_bad_address_or_mail_off_is_refused() {
    let (data, mut persona) = hooked("send");
    let to = "bob@example.com";
    assert_eq!(
        sent(&persona, &data, to, Effect::Deny),
        "mail/bob@example.com: denied by a rule"
    );
    assert!(sent(&persona, &data, to, Effect::Allow).starts_with("NO_SMTP"));
    assert!(sent(&persona, &data, "a b@x", Effect::Allow).starts_with("BAD_MAIL"));
    persona.mail = None;
    assert!(sent(&persona, &data, to, Effect::Allow).starts_with("NO_INBOX"));
}

#[test]
fn an_asked_send_raises_a_card_whose_approval_sends_it() {
    let (data, persona) = hooked("ask");
    let mut carded = None;
    let card = |what: (String, String), go: ask::Send| {
        carded = Some((what, go));
        Ok(())
    };
    let codes = Codes::default();
    let asked = answer(
        &data,
        &persona,
        send("bob@example.com"),
        &codes,
        |_| Effect::Ask,
        card,
    );
    assert!(asked.unwrap().starts_with("Asked the owner"));
    let ((what, detail), go) = carded.unwrap();
    assert_eq!(
        (what.as_str(), detail.as_str()),
        ("Ada · send mail to bob@example.com: Hi", "hello")
    );
    assert!(
        go().unwrap_err().starts_with("NO_SMTP"),
        "approving it sends"
    );
}
