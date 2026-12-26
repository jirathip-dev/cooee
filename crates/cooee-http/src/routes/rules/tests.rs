use std::fs;

use cooee_core::{Config, Providers, Shed, rules::Asks};
use cooee_hub::Seed;

use super::*;

#[test]
fn settings_lists_and_keeps_the_starter_rules_of_a_bot_on_the_computer() {
    let dir = std::env::temp_dir().join(format!("cooee-http-rules-{}", std::process::id()));
    let dir = crate::scratch::owned(dir);
    fs::remove_dir_all(&dir).ok();
    let (data, config) = (dir.join("data"), dir.join("config"));
    fs::create_dir_all(data.join("computer")).unwrap();
    fs::create_dir_all(config.join("agents/scout")).unwrap();
    let toml = "name = \"Scout\"\nagent = \"claude-acp\"\n";
    fs::write(config.join("agents/scout/agent.toml"), toml).unwrap();
    let hub = Hub::open(Seed {
        shed: Shed::new(Some(&dir.join("no-shed-dir"))),
        providers: Providers::default(),
        data: &data,
        config: &Config::default(),
    })
    .unwrap();
    let kept = || Kept::of(&hub, (&data, &config), "scout").unwrap();
    assert!(kept().rules().list().is_empty(), "the computer is off");

    fs::write(data.join("computer/on"), "").unwrap();
    let starters = kept().rules().list().to_vec();
    assert_eq!(starters.len(), 2);
    let there = FsPath::new("/home/bot/scout");
    assert!(starters.iter().all(|r| r.folder.as_deref() == Some(there)));

    let before = kept();
    Rules::set_asks(&before.home, before.folder.as_deref(), Asks::All).unwrap();
    assert_eq!(kept().mode().asks, Asks::All);
    assert_eq!(kept().rules().list(), starters);
}
