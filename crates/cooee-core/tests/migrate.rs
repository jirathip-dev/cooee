//! `cooee config migrate` keeps what a profile leaves out, never overwrites new-format files, and reruns cleanly.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use cooee_core::migrate::{self, State};

const DAY: &str = "2026-11-14";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn scratch(test: &str) -> (Scratch, PathBuf, PathBuf) {
    let root = env::temp_dir().join(format!("cooee-migrate-{test}-{}", std::process::id()));
    fs::remove_dir_all(&root).ok();
    let (config, data) = (root.join("config"), root.join("data"));
    fs::create_dir_all(&config).unwrap();
    fs::create_dir_all(&data).unwrap();
    (Scratch(root), config, data)
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

const ROUTINES: &str = r#"{ "format": 1, "routines": [ {
  "id": "r-1", "name": "Monday renewals", "trigger": { "schedule": "0 9 * * 1" },
  "place": { "in": "chat", "thread": "t-kai" }, "prompt": "Which renewals?",
  "made_in": "t-kai", "made_at": 1, "last_due": 0 } ] }"#;

#[test]
fn a_profile_with_an_empty_agent_is_refused_and_the_persona_keeps_its_own() {
    let (_s, config, data) = scratch("no-agent");
    put(
        &config.join("personas/kai.toml"),
        "name = \"Kai\"\nagent = \"claude-acp\"\nprofile = \"kai\"\n",
    );
    put(
        &config.join("profiles/kai.toml"),
        "name = \"kai\"\nlabel = \"Kai\"\nagent = \"\"\naccount = \"work\"\n",
    );
    let plan = migrate::plan(&config, &data, DAY);
    assert_eq!(plan.state(), State::Old);
    let lines = plan.lines();
    assert!(
        lines
            .iter()
            .any(|l| l.contains("`name` and `agent` are needed")),
        "{lines:?}"
    );
    plan.apply(|_| {}).unwrap();
    let toml = fs::read_to_string(config.join("agents/kai/agent.toml")).unwrap();
    assert!(toml.contains("agent = \"claude-acp\""), "{toml}");
}

#[test]
fn an_existing_routines_toml_is_never_overwritten() {
    let (_s, config, data) = scratch("routines-exist");
    put(&config.join("personas/kai.toml"), "name = \"Kai\"\n");
    put(&data.join("routines.json"), ROUTINES);
    let mine = "# my routines\n";
    put(&config.join("routines.toml"), mine);
    let plan = migrate::plan(&config, &data, DAY);
    let lines = plan.lines();
    assert!(
        lines.iter().any(|l| l.contains("routines.toml exists")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.starts_with("write  routines.toml")));
    plan.apply(|_| {}).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("routines.toml")).unwrap(),
        mine
    );
    assert!(!data.join("routine-runs.json").exists());
    let backup = data.join(format!("routines.json.bak-{DAY}"));
    assert_eq!(fs::read_to_string(backup).unwrap(), ROUTINES);
}

#[test]
fn a_rerun_after_agents_failed_to_commit_keeps_the_routines() {
    let (_s, config, data) = scratch("rerun");
    put(&config.join("personas/kai.toml"), "name = \"Kai\"\n");
    put(&data.join("routines.json"), ROUTINES);
    migrate::plan(&config, &data, DAY).apply(|_| {}).unwrap();
    let toml = fs::read_to_string(config.join("routines.toml")).unwrap();
    // As if the run stopped after the routines files were committed: no agents/, the old files back.
    fs::remove_dir_all(config.join("agents")).unwrap();
    fs::rename(
        config.join(format!("personas.bak-{DAY}")),
        config.join("personas"),
    )
    .unwrap();
    fs::rename(
        data.join(format!("routines.json.bak-{DAY}")),
        data.join("routines.json"),
    )
    .unwrap();
    put(&config.join("routines.toml"), &format!("{toml}# edited\n"));
    migrate::plan(&config, &data, DAY).apply(|_| {}).unwrap();
    assert_eq!(
        fs::read_to_string(config.join("routines.toml")).unwrap(),
        format!("{toml}# edited\n")
    );
    assert!(config.join("agents/kai/agent.toml").exists());
    let stray = |d: &Path| {
        fs::read_dir(d)
            .unwrap()
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(".migrating"))
    };
    assert!(!stray(&config) && !stray(&data));
}

#[test]
fn quiet_losses_are_named() {
    let (_s, config, data) = scratch("named");
    put(&config.join("personas/kai.toml"), "name = \"Kai\"\n");
    put(
        &config.join("profiles/kai.toml"),
        "name = \"kai\"\nlabel = \"Kai\"\nagent = \"claude-acp\"\n",
    );
    put(
        &config.join("personas/bo.toml"),
        "name = \"Bo\"\nprofile = \"bo\"\n",
    );
    put(
        &config.join("profiles/bo.toml"),
        "name = \"bo\"\nlabel = \"Bo\"\nagent = \"claude-acp\"\nsettings = \"gone.json\"\n",
    );
    put(&data.join("personas/kai/memory.jsonl"), "{ not json\n");
    let lines = migrate::plan(&config, &data, DAY).lines();
    let has = |s: &str| lines.iter().any(|l| l.contains(s));
    assert!(
        has("profiles/kai.toml: persona kai has its id"),
        "{lines:?}"
    );
    assert!(has("gone.json don't exist"), "{lines:?}");
    assert!(has("1 lines don't parse"), "{lines:?}");
}

#[test]
fn a_profile_whose_settings_are_gone_still_migrates_and_its_routing_is_kept() {
    let (_s, config, data) = scratch("settings-gone");
    put(
        &config.join("personas/bo.toml"),
        "name = \"Bo\"\nprofile = \"bo\"\n",
    );
    put(
        &config.join("profiles/bo.toml"),
        "name = \"bo\"\nlabel = \"Bo\"\nagent = \"claude-acp\"\nsettings = \"gone.json\"\n\
         mode = \"hand-off\"\nfallback = [{ agent = \"codex-acp\" }]\n\
         [purpose]\nrole = \"Bills\"\nuse = \"paying bills\"\n",
    );
    migrate::plan(&config, &data, DAY).apply(|_| {}).unwrap();
    let toml = fs::read_to_string(config.join("agents/bo/agent.toml")).unwrap();
    assert!(toml.contains("settings = \"gone.json\""), "{toml}");
    assert!(!config.join("agents/bo/gone.json").exists());
    for kept in ["mode = \"hand-off\"", "codex-acp", "paying bills"] {
        assert!(toml.contains(kept), "{kept}: {toml}");
    }
}
