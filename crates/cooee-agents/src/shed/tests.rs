use std::path::Path;

use serde_json::json;
use shed_client::{fake::Server, proto::Method};

use super::*;

fn asked(server: &Server) -> Vec<(Method, Value)> {
    let seen = server.seen().into_iter();
    seen.filter(|(m, _)| [Method::MachineAdd, Method::MachineRm].contains(m))
        .collect()
}

#[test]
fn the_bots_computer_is_linked_once_and_unlinked_only_when_shed_has_it() {
    let server = Server::start().unwrap();
    let shed = Shed::new(server.socket().parent());
    let config = Path::new("/data/computer/ssh_config");
    let machine = |config: &str, state: &str| {
        let flow = json!({ "state": state, "since": 0, "row": "" });
        json!([{ "name": "cooee-computer", "target": "cooee-computer", "ssh_config": config, "flow": flow }])
    };
    server.answer(Method::MachineAdd, json!({}));
    server.answer(Method::MachineRm, json!({}));
    server.answer(
        Method::MachineLs,
        machine("/data/computer/ssh_config", "up"),
    );
    shed.link("cooee-computer", config).unwrap();
    assert_eq!(asked(&server), [], "shed has it already");
    server.answer(
        Method::MachineLs,
        machine("/data/computer/ssh_config", "removed"),
    );
    shed.unlink("cooee-computer").unwrap();
    assert_eq!(asked(&server), [], "shed forgot it already");
    server.answer(
        Method::MachineLs,
        machine("/elsewhere/ssh_config", "offline"),
    );
    shed.link("cooee-computer", config).unwrap();
    let params =
        json!({ "name": "cooee-computer", "target": "cooee-computer", "ssh_config": config });
    assert_eq!(asked(&server), [(Method::MachineAdd, params)]);
    shed.unlink("cooee-computer").unwrap();
    assert_eq!(asked(&server)[1].0, Method::MachineRm);
}

#[test]
fn a_run_on_the_bots_computer_is_lent_the_sign_in_and_no_folder_of_this_mac() {
    let launch = Launch {
        env: vec![("PLAIN".to_owned(), "1".to_owned())],
        home: Some(("CLAUDE_CONFIG_DIR".to_owned(), "/mac/home".to_owned())),
        ..Launch::default()
    };
    let run = |launch: &Launch, name: &str| {
        let labels = BTreeMap::new();
        launch.run(name, ("claude-acp", &[]), Path::new("/w"), &labels)
    };
    let there = run(&launch, "cooee-computer/cooee-t").unwrap();
    assert_eq!(there.name.as_deref(), Some("cooee-t"));
    assert_eq!(there.machine.as_deref(), Some("cooee-computer"));
    assert_eq!(there.account.as_deref(), Some("default"));
    assert_eq!(there.env.keys().collect::<Vec<_>>(), ["PLAIN"]);
    let here = run(&launch, "cooee-t").unwrap();
    assert_eq!((here.machine, here.account), (None, None));
    assert_eq!(here.env["CLAUDE_CONFIG_DIR"], "/mac/home");
    let work = Launch {
        account: Some("work".to_owned()),
        ..launch.clone()
    };
    let lent = run(&work, "cooee-computer/cooee-t").unwrap().account;
    assert_eq!(lent.as_deref(), Some("work"));
    let flagged = Launch {
        args: vec!["--flag".to_owned()],
        ..launch
    };
    assert!(run(&flagged, "cooee-computer/cooee-t").is_err());
}
