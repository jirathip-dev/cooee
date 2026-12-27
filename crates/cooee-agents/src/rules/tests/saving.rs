use std::{fs, sync::Barrier, thread};

use super::*;
use crate::agents::home;

#[test]
fn rules_saved_at_once_are_all_kept_with_the_mode_set_meanwhile() {
    let config = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-rules-saving-{}", std::process::id())),
    );
    fs::create_dir_all(config.join("agents/kai")).unwrap();
    fs::write(config.join("agents/kai/agent.toml"), "name = \"Kai\"\n").unwrap();
    let kai = home(&config, "kai").unwrap();
    let start = Barrier::new(9);
    thread::scope(|s| {
        for n in 0..8 {
            let (kai, start) = (&kai, &start);
            s.spawn(move || {
                start.wait();
                let r = rule(Effect::Allow, Kind::Run, &format!("tool{n} *"));
                Rules::add(kai, None, r).unwrap();
            });
        }
        start.wait();
        Rules::set_asks(&kai, None, Asks::All).unwrap();
    });
    let rules = Rules::load(&kai, None);
    let mut kept: Vec<&str> = rules.list().iter().map(|r| r.pattern.as_str()).collect();
    kept.sort_unstable();
    let all: Vec<String> = (0..8).map(|n| format!("tool{n} *")).collect();
    assert_eq!(kept, all);
    assert_eq!(rules.asks(None), Asks::All);
}
