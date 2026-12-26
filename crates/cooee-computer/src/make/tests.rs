use std::{cell::RefCell, path::PathBuf};

use serde_json::json;

use super::*;
use crate::scratch::owned;

const OLD: &str = "cooee-computer:0";

struct Fake {
    made: RefCell<Option<(String, Value)>>,
    image: bool,
    fails: Option<&'static str>,
    off_at: Option<(&'static str, Place)>,
    ran: RefCell<Vec<String>>,
}

impl Fake {
    fn new(made: Option<(&str, &Value)>, image: bool) -> Self {
        let made = made.map(|(image, status)| (image.to_owned(), status.clone()));
        Self {
            made: RefCell::new(made),
            image,
            fails: None,
            off_at: None,
            ran: RefCell::default(),
        }
    }

    fn list(&self) -> String {
        let mut all = vec![listed("other", "x", &json!("running"))];
        let made = self.made.borrow();
        all.extend(
            made.iter()
                .map(|(image, status)| listed("cooee-computer", image, status)),
        );
        Value::Array(all).to_string()
    }

    fn becomes(&self, status: &str) {
        if let Some((_, was)) = self.made.borrow_mut().as_mut() {
            *was = json!(status);
        }
    }
}

fn listed(id: &str, image: &str, status: &Value) -> Value {
    json!({ "configuration": { "id": id, "image": { "reference": image } }, "status": status })
}

impl Tool for Fake {
    fn program(&self) -> Option<PathBuf> {
        Some("/opt/a tool/container".into())
    }

    fn run(&self, args: &[&str], input: &[u8]) -> Result<String, String> {
        let line = args.join(" ");
        self.ran.borrow_mut().push(line.clone());
        if line.ends_with(KEYS) {
            assert!(input.starts_with(b"ssh-ed25519 "));
        }
        if let Some((_, place)) = self.off_at.as_ref().filter(|(at, _)| line.starts_with(at)) {
            down(self, place).unwrap();
        }
        if self.fails.is_some_and(|f| line.starts_with(f)) {
            return Err(format!("{line} failed"));
        }
        match args.first().copied() {
            Some("run") => {
                *self.made.borrow_mut() = Some((Place::image(), json!("running")));
            }
            Some("delete") => *self.made.borrow_mut() = None,
            Some("start") => self.becomes("running"),
            Some("stop") => self.becomes("stopped"),
            _ => {}
        }
        match line.as_str() {
            "list --all --format json" => Ok(self.list()),
            l if l.starts_with("image inspect") && !self.image => Err("no such image".into()),
            l if l.ends_with("ssh_host_ed25519_key.pub") => Ok("ssh-ed25519 HOST root@a\n".into()),
            _ => Ok(String::new()),
        }
    }
}

struct Missing;

impl Tool for Missing {
    fn program(&self) -> Option<PathBuf> {
        None
    }

    fn run(&self, args: &[&str], _: &[u8]) -> Result<String, String> {
        Err(format!("ran {args:?} without the tool"))
    }
}

struct Says(&'static str);

impl Tool for Says {
    fn program(&self) -> Option<PathBuf> {
        Some("/opt/container".into())
    }

    fn run(&self, _: &[&str], _: &[u8]) -> Result<String, String> {
        Ok(self.0.to_owned())
    }
}

fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("cooee-computer-{name}-{}", std::process::id()));
    Place::new(&owned(dir), "cooee")
}

fn with(image: &str, status: &Value) -> Fake {
    Fake::new(Some((image, status)), true)
}

fn verbs(tool: &Fake) -> Vec<String> {
    let ran = tool.ran.borrow();
    let two = |l: &String| l.split(' ').take(2).collect::<Vec<_>>().join(" ");
    ran.iter()
        .map(two)
        .filter(|v| !v.starts_with("exec") && v != "system status")
        .collect()
}

#[test]
fn its_state_is_read_from_the_tool() {
    let p = place("state");
    let now = format!("docker.io/library/{}", Place::image());
    for (image, status, is) in [
        (now.as_str(), json!("running"), State::Running),
        (now.as_str(), json!({ "state": "running" }), State::Running),
        (now.as_str(), json!("stopped"), State::Stopped),
        (
            "docker.io/library/cooee-computer:0",
            json!("running"),
            State::Old { running: true },
        ),
        (
            "docker.io/library/cooee-computer:0",
            json!("stopped"),
            State::Old { running: false },
        ),
    ] {
        assert_eq!(state(&with(image, &status), &p), Ok(is));
    }
    assert_eq!(state(&Fake::new(None, true), &p), Ok(State::NotMade));
    assert_eq!(state(&Missing, &p), Ok(State::NoTool));
}

#[test]
fn a_new_computer_is_built_with_no_network_and_no_folder_of_this_mac() {
    let p = place("new");
    let tool = Fake::new(None, false);
    up(&tool, &p, &mut |_| {}).unwrap();
    let ran = tool.ran.borrow().join("\n");
    let run = ran.lines().find(|l| l.starts_with("run ")).unwrap();
    assert!(run.contains(" --network none "), "{run}");
    assert_eq!(run.matches("--volume").count(), 1, "{run}");
    assert!(
        run.contains(" --volume cooee-computer-home:/home "),
        "{run}"
    );
    assert!(ran.lines().any(|l| l.starts_with("build -t ")), "{ran}");
    assert!(p.wanted());
    let ssh = std::fs::read_to_string(p.ssh_config()).unwrap();
    assert!(
        ssh.contains("ProxyCommand \"/opt/a tool/container\" exec -i -u root cooee-computer "),
        "{ssh}"
    );
    let known = std::fs::read_to_string(p.known()).unwrap();
    assert_eq!(known, "cooee-computer ssh-ed25519 HOST root@a\n");
}

#[test]
fn an_older_computer_is_replaced_and_keeps_its_files() {
    let p = place("old");
    let tool = with(OLD, &json!("running"));
    up(&tool, &p, &mut |_| {}).unwrap();
    let kept = [
        "list --all",
        "image inspect",
        "volume inspect",
        "delete --force",
        "run --detach",
    ];
    assert_eq!(verbs(&tool), kept);
}

#[test]
fn an_older_computer_stays_when_the_new_one_cannot_be_built() {
    let p = place("offline");
    let mut tool = Fake::new(Some((OLD, &json!("running"))), false);
    tool.fails = Some("build ");
    up(&tool, &p, &mut |_| {}).unwrap_err();
    assert_eq!(state(&tool, &p), Ok(State::Old { running: true }));
}

#[test]
fn down_stops_an_older_computer_too() {
    let p = place("old-down");
    let tool = with(OLD, &json!("running"));
    down(&tool, &p).unwrap();
    assert_eq!(state(&tool, &p), Ok(State::Old { running: false }));
    down(&tool, &p).unwrap();
    let stops = verbs(&tool)
        .iter()
        .filter(|v| v.starts_with("stop"))
        .count();
    assert_eq!(stops, 1);
}

#[test]
fn down_fails_when_it_cannot_tell_whether_the_computer_runs() {
    let p = place("blind");
    p.open().unwrap();
    p.want(true).unwrap();
    let mut tool = with(&Place::image(), &json!("running"));
    tool.fails = Some("list ");
    let why = down(&tool, &p).unwrap_err();
    assert!(why.contains("list --all --format json failed"), "{why}");
    assert!(!p.wanted());
    assert_eq!(state(&tool, &p), Err(why.clone()));
    assert_eq!(restore(&tool, &p, &mut |_| {}), Err(why));
    tool.fails = None;
    assert_eq!(state(&tool, &p), Ok(State::Running));
    assert_eq!(restore(&tool, &p, &mut |_| {}), Ok(false));
    assert_eq!(state(&tool, &p), Ok(State::Stopped));
    let why = down(&Missing, &p).unwrap_err();
    assert!(why.contains("not installed"), "{why}");
}

#[test]
fn a_list_it_cannot_read_is_not_a_computer_that_is_off() {
    let p = place("unread");
    for status in [json!("unknown"), json!({}), Value::Null] {
        let tool = with(&Place::image(), &status);
        state(&tool, &p).unwrap_err();
        down(&tool, &p).unwrap_err();
    }
    for text in ["", "null", "{}", "[{}]", "Warning: not JSON"] {
        let tool = Says(text);
        state(&tool, &p).unwrap_err();
        down(&tool, &p).unwrap_err();
    }
    assert_eq!(state(&Says("[]"), &p), Ok(State::NotMade));
}

#[test]
fn turning_it_off_while_the_keeper_works_leaves_it_off() {
    for (at, made) in [
        ("build ", None),
        ("build ", Some((OLD, &json!("running")))),
        ("run ", None),
        ("exec ", None),
    ] {
        let p = place("off");
        p.open().unwrap();
        p.want(true).unwrap();
        let mut tool = Fake::new(made, false);
        tool.off_at = Some((at, p.clone()));
        assert_eq!(restore(&tool, &p, &mut |_| {}), Ok(false), "{at}");
        assert!(!p.wanted(), "{at}");
        let is = state(&tool, &p).unwrap();
        let on = matches!(is, State::Running | State::Old { running: true });
        assert!(!on, "{at} left it {is:?}");
        let ran = verbs(&tool).iter().any(|v| v.starts_with("run "));
        assert_eq!(ran, at != "build ", "{at}");
    }
}

#[test]
fn the_keeper_lets_cooee_in_again_after_a_half_finished_replacement() {
    let p = place("half");
    p.open().unwrap();
    p.want(true).unwrap();
    let mut tool = with(OLD, &json!("running"));
    tool.fails = Some("exec ");
    restore(&tool, &p, &mut |_| {}).unwrap_err();
    assert_eq!(state(&tool, &p), Ok(State::Running));
    assert!(!p.known().exists());
    tool.fails = None;
    assert_eq!(restore(&tool, &p, &mut |_| {}), Ok(true));
    let known = std::fs::read_to_string(p.known()).unwrap();
    assert_eq!(known, "cooee-computer ssh-ed25519 HOST root@a\n");
    let ran = tool.ran.borrow();
    assert_eq!(ran.iter().filter(|l| l.ends_with(KEYS)).count(), 2);
}

#[test]
fn up_and_down_touch_only_what_they_must() {
    let p = place("again");
    let running = with(&Place::image(), &json!("running"));
    up(&running, &p, &mut |_| {}).unwrap();
    assert_eq!(verbs(&running), ["list --all"]);
    let stopped = with(&Place::image(), &json!("stopped"));
    up(&stopped, &p, &mut |_| {}).unwrap();
    assert_eq!(verbs(&stopped), ["list --all", "start cooee-computer"]);
    down(&running, &p).unwrap();
    assert_eq!(running.ran.borrow().last().unwrap(), "stop cooee-computer");
    assert!(!p.wanted());
    let why = up(&Missing, &p, &mut |_| {}).unwrap_err();
    assert!(why.contains("brew install container"), "{why}");
}

#[test]
fn only_one_cooee_sets_the_computer_up_at_a_time() {
    let place = place("make-alone");
    place.open().unwrap();
    let server = place.making().unwrap();
    server.lock().unwrap();
    let mut server = Some(server);
    let tool = Fake::new(None, false);
    let mut heard = Vec::new();
    let mut say = |step: &str| {
        heard.push(step.to_owned());
        server.take();
    };
    up(&tool, &place, &mut say).unwrap();
    assert!(heard[0].starts_with("waiting"), "{heard:?}");
    assert_eq!(state(&tool, &place), Ok(State::Running));
}
