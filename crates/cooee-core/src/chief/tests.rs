use std::{
    fs,
    os::unix::fs::symlink,
    sync::{
        Barrier,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use super::*;

#[test]
fn chief_is_made_once_and_never_over_anything_at_its_folder() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-taken-{}", std::process::id())),
    );
    let chief = dir.join("agents").join(ID);
    let away = dir.join("away");
    let refused = || {
        let why = create(&dir, &dir, "fake-acp").unwrap_err().to_string();
        assert!(why.contains("is there already"), "{why}");
    };
    fs::create_dir_all(&chief).unwrap();
    fs::write(chief.join("INSTRUCTIONS.md"), "mine").unwrap();
    refused();
    symlink(&away, chief.join("agent.toml")).unwrap();
    refused();
    assert_eq!(fs::read_link(chief.join("agent.toml")).unwrap(), away);
    let left = fs::read_to_string(chief.join("INSTRUCTIONS.md")).unwrap();
    assert_eq!(left, "mine");
    assert!(!chief.join("CHARACTER.md").exists());
    fs::remove_dir_all(&chief).unwrap();
    symlink(&away, &chief).unwrap();
    refused();
    assert!(!away.exists());
    fs::remove_file(&chief).unwrap();
    for _ in 0..2 {
        let made = create(&dir, &dir, "fake-acp").unwrap();
        assert_eq!(made.role, Role::Chief);
        assert_eq!(made.character, CHARACTER);
        assert_eq!(made.instructions, INSTRUCTIONS);
    }
}

fn servers() -> Vec<mcp::Server> {
    let s = |name: &str, enabled| mcp::Server {
        name: name.to_owned(),
        command: "x".to_owned(),
        enabled,
        ..mcp::Server::default()
    };
    vec![s("files", true), s("mail", false)]
}

fn picks(server: &str) -> Vec<mcp::Pick> {
    vec![mcp::Pick {
        server: server.to_owned(),
        tools: None,
        account: None,
    }]
}

#[test]
fn chief_removes_or_switches_an_mcp_server_only_by_card() {
    let list = servers();
    let kai = Agent {
        id: "kai".to_owned(),
        mcp: picks("files"),
        ..Agent::default()
    };
    let err = Carded::mcp_remove(&list, std::slice::from_ref(&kai), "files").unwrap_err();
    assert!(err.starts_with("IN_USE: kai picks files"), "{err}");
    let c = Carded::mcp_remove(&list, &[kai], "mail").unwrap();
    assert!(matches!(c.change, Change::McpRemove(name) if name == "mail"));
    assert!(
        Carded::mcp_remove(&list, &[], "gone")
            .unwrap_err()
            .starts_with("NO_SERVER")
    );
    let on = Carded::mcp_switch(&list, "mail", true).unwrap();
    assert!(matches!(on.change, Change::McpSwitch(name, true) if name == "mail"));
    assert_eq!(on.title, "turn on MCP server mail");
    assert!(
        Carded::mcp_switch(&list, "files", true).is_err(),
        "on already"
    );
}

#[test]
fn an_access_card_is_agent_tomls_diff_and_names_only_known_servers() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-access-{}", std::process::id())),
    );
    let home = dir.join("agents/kai");
    fs::create_dir_all(&home).unwrap();
    fs::write(
        home.join("agent.toml"),
        "name = \"Kai\" # mine\nagent = \"fake-acp\"\n",
    )
    .unwrap();
    let ask = |server: &str| Access {
        env: None,
        mcp: Some(picks(server)),
    };
    let err = Carded::access(&dir, "kai", ask("gone"), &servers()).unwrap_err();
    assert_eq!(err, "NO_SERVER: no MCP server gone");
    let c = Carded::access(&dir, "kai", ask("files"), &servers()).unwrap();
    let Change::File { text, .. } = &c.change else {
        panic!("{:?}", c.change)
    };
    assert!(text.starts_with("name = \"Kai\" # mine\n"), "{text}");
    assert!(text.contains("server = \"files\""), "{text}");
    assert_eq!(c.title, "change kai's variables or MCP servers");
    fs::remove_dir_all(&dir).ok();
}

fn approve(c: &Carded) -> io::Result<()> {
    let Change::File {
        path,
        home,
        version,
        text,
    } = &c.change
    else {
        panic!("{:?}", c.change)
    };
    write_carded(path, home.as_ref(), version, text)
}

fn kai(name: &str, toml: &str) -> PathBuf {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-chief-{name}-{}", std::process::id())),
    );
    let home = dir.join("agents/kai");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("agent.toml"), toml).unwrap();
    dir
}

#[test]
fn a_card_approved_for_an_archived_bot_is_refused_and_the_bot_still_comes_back() {
    let toml = "name = \"Kai\"\nagent = \"fake-acp\"\n";
    let dir = kai("archived", toml);
    let ask = Access {
        env: None,
        mcp: Some(picks("files")),
    };
    let card = Carded::access(&dir, "kai", ask, &servers()).unwrap();
    archive(&dir, "kai").unwrap();
    let why = approve(&card).unwrap_err().to_string();
    assert!(why.contains("nothing was written"), "{why}");
    assert!(!dir.join("agents/kai").exists());
    restore(&dir, "kai").unwrap();
    let back = fs::read_to_string(dir.join("agents/kai/agent.toml")).unwrap();
    assert_eq!(back, toml);
}

#[test]
fn a_card_approved_for_a_bot_replaced_by_an_identical_one_is_refused() {
    let toml = "name = \"Kai\"\nagent = \"fake-acp\"\n";
    let dir = kai("replaced", toml);
    let file = dir.join("agents/kai/agent.toml");
    let made = fs::metadata(&file).unwrap().modified().unwrap();
    let ask = Access {
        env: None,
        mcp: Some(picks("files")),
    };
    let card = Carded::access(&dir, "kai", ask, &servers()).unwrap();
    let was = disk::version(&[&file]);
    fs::rename(dir.join("agents/kai"), dir.join("away")).unwrap();
    drop(agents::make(&dir, "kai", &[("agent.toml", toml)]).unwrap());
    let new = fs::File::options().write(true).open(&file).unwrap();
    new.set_modified(made).unwrap();
    assert_eq!(disk::version(&[&file]), was);
    let why = approve(&card).unwrap_err().to_string();
    assert!(why.contains("nothing was written"), "{why}");
    assert_eq!(fs::read_to_string(&file).unwrap(), toml);
}

#[test]
fn an_access_card_starts_from_the_file_as_it_is_now() {
    let dir = kai(
        "now",
        "name = \"Kai\"\nagent = \"fake-acp\"\n[env]\nMODE = \"new\"\n\
         [[mcp]]\nserver = \"mail\"\n[[mcp]]\nserver = \"files\"\n",
    );
    let ask = Access {
        env: None,
        mcp: Some(picks("files")),
    };
    approve(&Carded::access(&dir, "kai", ask, &servers()).unwrap()).unwrap();
    let kai = agents::find(Some(&dir), &dir, "kai").unwrap();
    assert_eq!(kai.mcp, picks("files"));
    assert_eq!(kai.env.get("MODE").map(String::as_str), Some("new"));
}

#[test]
fn a_card_made_while_the_file_is_saved_never_undoes_that_save() {
    let dir = kai("racing", "");
    let config = dir.join("config.toml");
    fs::write(&config, "port = 1\n").unwrap();
    let done = AtomicBool::new(false);
    thread::scope(|s| {
        s.spawn(|| {
            for port in (2..60000).cycle() {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                let set = serde_json::json!({ "port": port });
                let card = Carded::config(&config, set.as_object().unwrap(), &[]).unwrap();
                approve(&card).ok();
            }
        });
        let mut undone = Vec::new();
        for n in 0..150 {
            let root = PathBuf::from(format!("/srv/{n}"));
            crate::change_roots(&config, |r| *r = vec![root.clone()]).unwrap();
            thread::yield_now();
            let now = Config::load(&config).unwrap().roots;
            if now != [root] {
                undone.push((n, now));
            }
        }
        done.store(true, Ordering::Relaxed);
        assert!(undone.is_empty(), "{undone:?}");
    });
}

#[test]
fn archiving_and_restoring_wait_for_a_save_and_a_change_queued_before_misses_the_replacement() {
    let toml = "name = \"Kai\"\nagent = \"fake-acp\"\n";
    let dir = kai("queued", toml);
    let (live, old) = (dir.join("agents/kai"), agents::home(&dir, "kai").unwrap());
    drop(agents::make(&dir, "zoe", &[("agent.toml", toml)]).unwrap());
    let waits = |step: &(dyn Fn() + Sync), there: bool| {
        let held = agents::hold(&dir, "kai").unwrap();
        let start = Barrier::new(2);
        thread::scope(|s| {
            s.spawn(|| {
                start.wait();
                step();
            });
            start.wait();
            for n in 0..50 {
                agents::switched(&dir, &dir, "zoe", &format!("agent{n}")).unwrap();
            }
            assert_eq!(live.exists(), there);
            drop(held);
        });
        assert_eq!(live.exists(), !there);
    };
    waits(&|| archive(&dir, "kai").unwrap(), true);
    waits(&|| restore(&dir, "kai").unwrap(), false);
    drop(old.hold().unwrap());
    archive(&dir, "kai").unwrap();
    drop(agents::make(&dir, "kai", &[("agent.toml", toml)]).unwrap());
    assert_eq!(old.hold().unwrap_err().kind(), io::ErrorKind::NotFound);
    assert!(
        restore(&dir, "kai")
            .unwrap_err()
            .to_string()
            .contains("taken")
    );
}
