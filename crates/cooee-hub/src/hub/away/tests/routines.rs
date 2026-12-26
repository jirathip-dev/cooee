use cooee_core::{
    Config, Providers, Shed,
    logins::Logins,
    routines::{
        Mark, Who,
        runtime::{Host, Launch},
    },
};

use super::{super::super::tests::hub_with, super::super::tests::until, *};

pub(super) fn with_scout(name: &str, server: &Server) -> (PathBuf, Arc<Hub>) {
    let dir = scratch(name);
    let config = dir.join("config");
    fs::create_dir_all(config.join("agents/scout")).unwrap();
    let scout = "name = \"Scout\"\nagent = \"claude-acp\"\n";
    fs::write(config.join("agents/scout/agent.toml"), scout).unwrap();
    let config = Config {
        path: Some(config.join("config.toml")),
        ..Config::default()
    };
    let hub = hub_with(&dir, server, Providers::default(), &config);
    let shed = Shed::new(server.socket().parent());
    let logins = Logins::new(shed, Providers::default(), &dir.join("data"));
    hub.launch_with(logins);
    (dir, hub)
}

fn runs(hub: &Hub, key: &str, folder: &Path) -> Thread {
    let who = Who {
        agent: "claude-acp".to_owned(),
        profile: "scout".to_owned(),
        folder: folder.to_owned(),
        ..Who::default()
    };
    let routine = Mark {
        id: "r-1".to_owned(),
        name: "nightly".to_owned(),
    };
    let launch = Launch {
        text: "go",
        key,
        routine: &routine,
        policy: None,
    };
    let id = Host::start(hub, &who, launch).unwrap();
    until(|| hub.thread(&id).unwrap().1.state != "connecting");
    let (thread, turn) = hub.thread(&id).unwrap();
    assert_eq!(turn.state, "working", "{:?}", turn.note);
    thread
}

#[test]
fn a_routine_made_on_the_computer_runs_there_and_on_this_mac_while_that_is_off() {
    let server = shed_with_a_computer();
    let (dir, hub) = with_scout("away-routine", &server);
    let off = runs(&hub, "k1", Path::new(THERE));
    assert_eq!((machine(&off.terminal), &off.folder), (None, &None));

    turn_on(&dir);
    let home = cooee_core::env_var("HOME").map(PathBuf::from).unwrap();
    for (key, folder) in [("k2", THERE.into()), ("k3", PathBuf::new()), ("k4", home)] {
        let there = runs(&hub, key, &folder);
        assert_eq!(machine(&there.terminal), Some("cooee-computer"), "{key}");
        assert_eq!(there.folder.as_deref(), Some(Path::new(THERE)));
        assert_eq!(last(&server, Method::Run).unwrap()["cwd"], json!(THERE));
    }
}
