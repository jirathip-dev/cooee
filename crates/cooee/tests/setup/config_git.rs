use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

use crate::support::scratch;

const BIN: &str = env!("CARGO_BIN_EXE_cooee");

fn run(home: &Path, prog: &str, args: &[&str]) -> Output {
    Command::new(prog)
        .args(args)
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "owner")
        .env("GIT_AUTHOR_EMAIL", "owner@example.com")
        .env("GIT_COMMITTER_NAME", "owner")
        .env("GIT_COMMITTER_EMAIL", "owner@example.com")
        .output()
        .unwrap()
}

fn git(home: &Path, dir: &Path, args: &[&str]) -> String {
    let mut all = vec!["-C", dir.to_str().unwrap()];
    all.extend_from_slice(args);
    let out = run(home, "git", &all);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn init_git_commits_the_config_without_its_secrets_once() {
    let home = scratch("config-git");
    let dir = home.join("config");
    fs::create_dir_all(dir.join("agents/coder")).unwrap();
    fs::create_dir_all(dir.join("secrets")).unwrap();
    fs::write(dir.join("config.toml"), "port = 4100\n").unwrap();
    fs::write(dir.join("agents/coder/agent.toml"), "name = \"Coder\"\n").unwrap();
    fs::write(dir.join("secrets/TOKEN"), "s3cret\n").unwrap();
    fs::write(dir.join("apns.p8"), "placeholder-key\n").unwrap();
    let config = dir.join("config.toml");
    let args = [
        "config",
        "init",
        "--git",
        "--config",
        config.to_str().unwrap(),
    ];

    let first = run(&home, BIN, &args);
    assert!(first.status.success(), "{first:?}");
    let files = git(&home, &dir, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(
        files.lines().collect::<Vec<_>>(),
        [".gitignore", "agents/coder/agent.toml", "config.toml"]
    );
    assert_eq!(git(&home, &dir, &["rev-list", "--count", "--all"]), "1\n");
    assert_eq!(git(&home, &dir, &["remote"]), "");

    let head = git(&home, &dir, &["rev-parse", "HEAD"]);
    fs::write(dir.join("routines.toml"), "").unwrap();
    let second = run(&home, BIN, &args);
    assert!(!second.status.success(), "{second:?}");
    assert!(String::from_utf8_lossy(&second.stderr).contains("a git repo already"));
    assert_eq!(git(&home, &dir, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&home, &dir, &["rev-list", "--count", "--all"]), "1\n");
    assert_eq!(
        git(&home, &dir, &["status", "--porcelain"]),
        "?? routines.toml\n"
    );
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn init_git_keeps_the_owners_gitignore() {
    let home = scratch("config-git-own");
    let dir = home.join("config");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(".gitignore"), "mine\n").unwrap();
    fs::write(dir.join("mine"), "").unwrap();
    let config = dir.join("config.toml");
    let args = [
        "config",
        "init",
        "--git",
        "--config",
        config.to_str().unwrap(),
    ];

    let out = run(&home, BIN, &args);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read_to_string(dir.join(".gitignore")).unwrap(),
        "mine\n"
    );
    let files = git(&home, &dir, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(files, ".gitignore\n");
    fs::remove_dir_all(&home).unwrap();
}
