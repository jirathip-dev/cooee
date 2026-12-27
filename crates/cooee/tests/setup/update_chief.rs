use std::fs;

use serde_json::{Value, json};

use crate::{
    setup::{CHIEF, Mac, RESTART, SHA, files, says, updating},
    support::{FakeShed, version},
};

fn signed_in(name: &str, ready: &[&str], chief: bool) -> Mac {
    let mac = updating(name, true, &says(SHA));
    if !chief {
        fs::remove_dir_all(mac.chief().parent().unwrap()).unwrap();
    }
    let shed = FakeShed::start(&mac.home.join("Library/Caches/shed"), version());
    let agents: Vec<Value> = ["alpha", "fake", "zeta"]
        .iter()
        .map(|p| {
            let id = format!("{p}-acp");
            let installed = json!({ "id": id, "version": "1", "distribution": "npx", "cmd": [] });
            json!({ "id": id, "installed": installed, "provider": { "id": id, "agent": p } })
        })
        .collect();
    fs::write(shed.dir.join("agents.json"), json!(agents).to_string()).unwrap();
    for p in ["alpha", "fake", "zeta"] {
        let (state, flow_state) = if ready.contains(&p) {
            ("ready", "signed_in")
        } else {
            ("signed-out", "signed_out")
        };
        shed.put_account(json!({
            "provider": p,
            "name": "default",
            "state": state,
            "flow": { "state": flow_state, "since": 1, "row": "" },
            "line": ""
        }));
    }
    Mac {
        _shed: Some(shed),
        ..mac
    }
}

fn config_files(mac: &Mac) -> Vec<String> {
    files(mac.config().parent().unwrap())
}

#[test]
fn update_on_an_install_with_no_chief_makes_it_with_the_first_signed_in_agent_and_changes_nothing_else()
 {
    let mac = signed_in("up-c", &["fake", "zeta"], false);
    let before = config_files(&mac);
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    let chief = fs::read_to_string(mac.chief()).unwrap();
    assert!(
        chief.contains("role = \"chief\"") && chief.contains("agent = \"fake-acp\""),
        "{chief}"
    );
    let added: Vec<String> = config_files(&mac)
        .into_iter()
        .filter(|f| !before.contains(f))
        .collect();
    assert!(
        !added.is_empty()
            && added
                .iter()
                .all(|f| f.starts_with("agents/chief/") || f == "agents/chief.lock"),
        "{added:?}"
    );
    let changes = mac.changes();
    assert!(
        changes.len() == 1 && changes[0].starts_with(RESTART),
        "{changes:?}"
    );
}

#[test]
fn update_leaves_an_existing_chief_as_it_is() {
    let mac = signed_in("up-ck", &["fake"], true);
    let before = config_files(&mac);
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(fs::read_to_string(mac.chief()).unwrap(), CHIEF);
    assert_eq!(config_files(&mac), before);
}

#[test]
fn update_with_no_signed_in_agent_warns_and_makes_no_chief() {
    let mac = signed_in("up-cn", &[], false);
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(!mac.chief().parent().unwrap().exists());
    assert!(
        mac.log()
            .contains("warn no Chief: no agent is signed in here"),
        "{}",
        mac.log()
    );
}

#[test]
fn doctor_names_fix_for_no_chief_and_doctor_fix_makes_it() {
    let mac = signed_in("doc-c", &["zeta"], false);
    let out = mac.cooee(&["doctor"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("warn no Chief\n     fix: cooee doctor --fix\n"),
        "{stdout}"
    );
    assert!(!mac.chief().parent().unwrap().exists());
    let out = mac.cooee(&["doctor", "--fix"]);
    let chief = fs::read_to_string(mac.chief()).unwrap_or_default();
    assert!(chief.contains("agent = \"zeta-acp\""), "{out:?}");
    let out = mac.cooee(&["doctor"]);
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("no Chief"),
        "{out:?}"
    );
    assert_eq!(mac.changes(), Vec::<String>::new());
}
