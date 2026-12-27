use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use cooee_core::routines::Schedule;

use crate::support::scratch;

fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("samples/agents")
}

fn files(root: &Path, at: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(at).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(root, &p, out);
        } else {
            out.push(p.strip_prefix(root).unwrap().display().to_string());
        }
    }
    out.sort();
}

fn cooee(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cooee"))
        .arg("--config")
        .arg(dir.join("config.toml"))
        .args(args)
        .output()
        .unwrap()
}

fn cli(dir: &Path, args: &[&str]) -> String {
    let out = cooee(dir, args);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn every_sample_is_added_listed_and_valid() {
    let dir = scratch("samples-all");
    let listed = cli(&dir, &["agent", "add", "--list"]);
    let mut ids: Vec<String> = fs::read_dir(samples())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["planner", "researcher", "writer"]);
    let rows: Vec<(&str, &str)> = listed.lines().map(|l| l.split_once(' ').unwrap()).collect();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), ids);
    assert!(rows.iter().all(|r| !r.1.trim().is_empty()), "{listed}");
    for id in &ids {
        let said = cli(&dir, &["agent", "add", "--from", id]);
        assert!(said.contains(&format!("added agent {id}")), "{said}");
        let (src, dst) = (samples().join(id), dir.join("agents").join(id));
        let (mut want, mut got) = (Vec::new(), Vec::new());
        files(&src, &src, &mut want);
        files(&dst, &dst, &mut got);
        assert_eq!(got, want, "{id}");
        for f in &want {
            assert_eq!(
                fs::read(src.join(f)).unwrap(),
                fs::read(dst.join(f)).unwrap()
            );
        }
        assert_eq!(fs::read_to_string(dst.join("memory.md")).unwrap(), "");
        let toml = fs::read_to_string(dst.join("agent.toml")).unwrap();
        let parsed: cooee_core::agents::Agent = toml::from_str(&toml).unwrap();
        assert_eq!(parsed.cards.as_deref(), Some("show"), "{id}");
        let keys = toml::from_str(&toml).unwrap();
        let unknown = cooee_core::unknown_keys::<cooee_core::agents::Agent>(keys).unwrap();
        assert!(unknown.is_empty(), "{id}: {unknown:?}");
        assert!(!toml.contains("blocks"), "{id}: {toml}");
        if let Ok(t) = fs::read_to_string(dst.join("routine.toml")) {
            let r: toml::Table = toml::from_str(&t).unwrap();
            Schedule::parse(r["when"].as_str().unwrap()).unwrap();
            assert!(!r["name"].as_str().unwrap().is_empty() && r["prompt"].is_str());
        }
    }
}

#[test]
fn an_id_that_is_taken_is_refused() {
    let dir = scratch("samples-taken");
    cli(&dir, &["agent", "add", "--from", "writer", "--id", "kai"]);
    let toml = dir.join("agents/kai/agent.toml");
    fs::write(&toml, "name = \"Kai\"\nagent = \"fake-acp\"\n").unwrap();
    cli(&dir, &["agent", "add", "--from", "writer"]);
    for args in [
        ["agent", "add", "--from", "planner", "--id", "kai"],
        ["agent", "add", "--from", "planner", "--id", "writer"],
    ] {
        let out = cooee(&dir, &args);
        assert!(!out.status.success(), "{out:?}");
        let why = String::from_utf8(out.stderr).unwrap();
        assert!(why.contains("is taken"), "{why}");
    }
    assert_eq!(
        fs::read_to_string(&toml).unwrap(),
        "name = \"Kai\"\nagent = \"fake-acp\"\n"
    );
}

#[test]
fn two_samples_added_under_one_id_at_once_make_one_whole_agent() {
    let dir = scratch("samples-at-once");
    for n in 0..10 {
        let id = format!("kai-{n}");
        let adding = ["planner", "writer"].map(|from| {
            let add = Command::new(env!("CARGO_BIN_EXE_cooee"))
                .arg("--config")
                .arg(dir.join("config.toml"))
                .args(["agent", "add", "--from", from, "--id", &id])
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn();
            (from, add.unwrap())
        });
        let mut made = Vec::new();
        for (from, add) in adding {
            let out = add.wait_with_output().unwrap();
            if out.status.success() {
                made.push(from);
            } else {
                let why = String::from_utf8(out.stderr).unwrap();
                assert!(why.contains("is taken"), "{why}");
            }
        }
        let [from] = made[..] else {
            panic!("{id}: {made:?}")
        };
        for f in ["agent.toml", "CHARACTER.md", "INSTRUCTIONS.md"] {
            assert_eq!(
                fs::read(dir.join("agents").join(&id).join(f)).unwrap(),
                fs::read(samples().join(from).join(f)).unwrap(),
                "{id}: {f}"
            );
        }
    }
}
