use std::{
    os::unix::fs::symlink,
    path::PathBuf,
    sync::{
        Barrier,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use super::*;
use crate::{
    agents::{home::lock_beside, main_chat::set_main, remove},
    rules::{Asks, Rules},
};

mod unknown;

fn scratch(name: &str) -> PathBuf {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-save-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    dir
}

fn named(name: &str) -> Agent {
    Agent {
        name: name.to_owned(),
        agent: "one".to_owned(),
        ..Agent::default()
    }
}

#[test]
fn two_saves_of_a_bot_at_once_keep_both() {
    let dir = scratch("both");
    save(&dir, &dir, named("Kai")).unwrap();
    for n in 0..20 {
        let (agent, chat) = (format!("agent{n}"), format!("chat{n}"));
        let start = Barrier::new(2);
        thread::scope(|s| {
            s.spawn(|| {
                start.wait();
                switched(&dir, &dir, "kai", &agent).unwrap();
            });
            start.wait();
            set_main(&dir, &dir, "kai", &chat).unwrap();
        });
        let kai = find(Some(&dir), &dir, "kai").unwrap();
        assert_eq!((kai.agent, kai.main), (agent, chat));
    }
}

#[test]
fn a_settings_save_racing_another_change_is_stale_or_kept_never_both_told_saved_and_lost() {
    let dir = scratch("stale");
    save(&dir, &dir, named("Kai")).unwrap();
    for n in 0..20 {
        let read = find(Some(&dir), &dir, "kai").unwrap();
        let (name, chat) = (format!("Kai {n}"), format!("chat{n}"));
        let start = Barrier::new(2);
        let saved = thread::scope(|s| {
            let editor = s.spawn(|| {
                start.wait();
                let a = Agent {
                    name: name.clone(),
                    ..read
                };
                save(&dir, &dir, a)
            });
            start.wait();
            set_main(&dir, &dir, "kai", &chat).unwrap();
            editor.join().unwrap()
        });
        let kai = find(Some(&dir), &dir, "kai").unwrap();
        assert_eq!(kai.main, chat);
        match saved {
            Ok(_) => assert_eq!(kai.name, name),
            Err(e) => assert!(e.to_string().contains("changed on disk, reload"), "{e}"),
        }
    }
}

#[test]
fn two_new_bots_of_one_name_at_once_make_one() {
    let dir = scratch("fresh");
    for n in 0..20 {
        let name = format!("Kai {n}");
        let start = Barrier::new(2);
        let create = || {
            start.wait();
            save(&dir, &dir, named(&name)).is_ok()
        };
        let made = thread::scope(|s| {
            let other = s.spawn(create);
            [create(), other.join().unwrap()]
        });
        assert_eq!(made.iter().filter(|m| **m).count(), 1, "{name}");
    }
}

#[test]
fn a_connector_taken_out_leaves_the_other_picks() {
    let dir = scratch("unpick");
    save(&dir, &dir, named("Kai")).unwrap();
    let pick_of =
        |server: &str| serde_json::from_value(serde_json::json!({ "server": server })).unwrap();
    pick(&dir, &dir, "kai", vec![pick_of("mail"), pick_of("web")]).unwrap();
    let kai = unpick(&dir, &dir, "kai", "mail").unwrap();
    let left: Vec<&str> = kai.mcp.iter().map(|p| p.server.as_str()).collect();
    assert_eq!(left, ["web"]);
}

#[test]
fn an_edit_told_saved_while_its_bot_is_still_being_made_stays() {
    let dir = scratch("making");
    for n in 0..60 {
        let id = format!("kai-{n}");
        thread::scope(|s| {
            let editor = s.spawn(|| {
                loop {
                    let Ok(read) = find(Some(&dir), &dir, &id) else {
                        thread::yield_now();
                        continue;
                    };
                    let a = Agent {
                        instructions: "edited".to_owned(),
                        ..read
                    };
                    if save(&dir, &dir, a).is_ok() {
                        break;
                    }
                }
            });
            let a = Agent {
                instructions: "original".to_owned(),
                character: "calm".to_owned(),
                ..named(&format!("Kai {n}"))
            };
            save(&dir, &dir, a).unwrap();
            editor.join().unwrap();
        });
        let kai = find(Some(&dir), &dir, &id).unwrap();
        assert_eq!(
            (kai.instructions.as_str(), kai.character.as_str()),
            ("edited", "calm")
        );
        remove(&home(&dir, &id).unwrap(), || Ok(())).unwrap();
    }
}

#[test]
fn a_rename_from_settings_never_undoes_an_agent_switch_it_did_not_read() {
    let dir = scratch("undo");
    save(&dir, &dir, named("Kai")).unwrap();
    let done = AtomicBool::new(false);
    thread::scope(|s| {
        s.spawn(|| {
            for n in 0.. {
                if done.load(Ordering::Relaxed) {
                    break;
                }
                let read = find(Some(&dir), &dir, "kai").unwrap();
                let name = format!("Kai {n}");
                save(&dir, &dir, Agent { name, ..read }).ok();
            }
        });
        let mut undone = Vec::new();
        for n in 0..400 {
            let agent = format!("agent{n}");
            switched(&dir, &dir, "kai", &agent).unwrap();
            thread::yield_now();
            let now = find(Some(&dir), &dir, "kai").unwrap().agent;
            if now != agent {
                undone.push((agent, now));
            }
        }
        done.store(true, Ordering::Relaxed);
        assert!(undone.is_empty(), "{undone:?}");
    });
}

#[test]
fn a_change_waiting_on_a_bot_never_lands_in_the_one_that_took_its_id() {
    let dir = scratch("replaced");
    save(&dir, &dir, named("Kai")).unwrap();
    let old = home(&dir, "kai").unwrap();
    let away = dir.join("agents/.away");
    fs::rename(old.path(), &away).unwrap();
    save(&dir, &dir, named("Kai")).unwrap();
    let gone = |r: io::Result<()>| assert_eq!(r.unwrap_err().kind(), io::ErrorKind::NotFound);
    gone(old.hold().map(drop));
    gone(Rules::set_asks(&old, None, Asks::All));
    let dropped = AtomicBool::new(false);
    let first = || {
        dropped.store(true, Ordering::Relaxed);
        Ok(())
    };
    gone(remove(&old, first));
    assert!(!dropped.load(Ordering::Relaxed));
    let new = home(&dir, "kai").unwrap();
    assert!(!new.path().join("rules.toml").exists());
    remove(&new, || Ok(())).unwrap();
    gone(old.hold().map(drop));
    fs::rename(&away, old.path()).unwrap();
    old.hold().unwrap();
}

#[test]
fn a_held_bot_is_not_deleted_edited_or_made_until_it_is_let_go() {
    let dir = scratch("held");
    save(&dir, &dir, named("Kai")).unwrap();
    save(&dir, &dir, named("Zoe")).unwrap();
    let kai = home(&dir, "kai").unwrap();
    let steps: [&(dyn Fn() + Sync); 4] = [
        &|| drop(switched(&dir, &dir, "kai", "two").unwrap()),
        &|| Rules::set_asks(&kai, None, Asks::All).unwrap(),
        &|| remove(&kai, || Ok(())).unwrap(),
        &|| drop(make(&dir, "kai", &[("agent.toml", "")]).unwrap()),
    ];
    for step in steps {
        let held = hold(&dir, "kai").unwrap();
        let start = Barrier::new(2);
        thread::scope(|s| {
            let step = s.spawn(|| {
                start.wait();
                step();
            });
            start.wait();
            for n in 0..50 {
                switched(&dir, &dir, "zoe", &format!("agent{n}")).unwrap();
            }
            assert!(!step.is_finished());
            drop(held);
        });
    }
}

#[test]
fn instructions_that_cannot_be_read_are_never_saved_over() {
    let dir = scratch("unread");
    save(&dir, &dir, named("Kai")).unwrap();
    let file = dir.join("agents/kai/INSTRUCTIONS.md");
    let before = fs::read(dir.join("agents/kai/agent.toml")).unwrap();
    let rename = |read: Agent| {
        let name = "Kay".to_owned();
        save(&dir, &dir, Agent { name, ..read }).unwrap_err()
    };
    fs::remove_file(&file).unwrap();
    let missing = find(Some(&dir), &dir, "kai").unwrap();
    symlink(&file, &file).unwrap();
    let unread = find(Some(&dir), &dir, "kai").unwrap();
    assert_ne!(missing.version, unread.version);
    let version = String::new();
    for read in [missing.clone(), unread, Agent { version, ..missing }] {
        let why = rename(read).to_string();
        assert!(why.contains("INSTRUCTIONS.md"), "{why}");
        assert!(fs::symlink_metadata(&file).unwrap().is_symlink());
    }
    fs::remove_file(&file).unwrap();
    fs::write(&file, b"caf\xe9").unwrap();
    let why = rename(find(Some(&dir), &dir, "kai").unwrap());
    assert_eq!(why.kind(), io::ErrorKind::InvalidData);
    assert_eq!(fs::read(&file).unwrap(), b"caf\xe9");
    let after = fs::read(dir.join("agents/kai/agent.toml")).unwrap();
    assert_eq!(after, before);
}

#[test]
fn a_link_to_a_missing_file_is_never_saved_over() {
    let dir = scratch("dangling");
    save(&dir, &dir, named("Kai")).unwrap();
    let kai = home(&dir, "kai").unwrap();
    let away = dir.join("notes/kai.md");
    for name in ["INSTRUCTIONS.md", "CHARACTER.md", "rules.toml"] {
        let file = kai.path().join(name);
        fs::remove_file(&file).ok();
        let missing = find(Some(&dir), &dir, "kai").unwrap().version;
        symlink(&away, &file).unwrap();
        let read = find(Some(&dir), &dir, "kai").unwrap();
        let why = if name == "rules.toml" {
            Rules::set_asks(&kai, None, Asks::All).unwrap_err()
        } else {
            assert_ne!(read.version, missing);
            let name = "Kay".to_owned();
            save(&dir, &dir, Agent { name, ..read }).unwrap_err()
        };
        assert!(why.to_string().contains(name), "{why}");
        assert_eq!(fs::read_link(&file).unwrap(), away);
        assert_eq!(find(Some(&dir), &dir, "kai").unwrap().name, "Kai");
        fs::remove_file(&file).unwrap();
    }
}

#[test]
fn a_bot_with_the_longest_id_a_folder_can_have_is_saved_and_held() {
    let dir = scratch("long");
    for len in [250, 251, 255] {
        let id = "k".repeat(len);
        let d = dir.join("agents").join(&id);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("agent.toml"), "name = \"Kai\"\nagent = \"one\"\n").unwrap();
        let read = find(Some(&dir), &dir, &id).unwrap();
        let name = "Kay".to_owned();
        save(&dir, &dir, Agent { name, ..read }).unwrap();
        let kai = home(&dir, &id).unwrap();
        Rules::set_asks(&kai, None, Asks::All).unwrap();
        let held = kai.hold().unwrap();
        let other = cooee_base::lock_file(&lock_beside(&d)).unwrap();
        assert!(matches!(
            other.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        drop(held);
        drop(hold(&dir, &id).unwrap());
        remove(&kai, || Ok(())).unwrap();
        drop(make(&dir, &id, &[("agent.toml", "")]).unwrap());
    }
}

#[test]
fn a_bot_that_could_not_be_made_whole_leaves_its_id_free() {
    let dir = scratch("half");
    let bad = [("agent.toml", "name = \"Kai\"\n"), ("agent.toml/x", "")];
    make(&dir, "kai", &bad).unwrap_err();
    assert!(!dir.join("agents/kai").exists());
    drop(make(&dir, "kai", &bad[..1]).unwrap());
    let taken = make(&dir, "kai", &bad[..1]).unwrap_err();
    assert_eq!(taken.kind(), io::ErrorKind::AlreadyExists);
}
