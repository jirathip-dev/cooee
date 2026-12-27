use std::fs;

use cooee_core::{Providers, Shed, logins::Logins};

use crate::{
    hub::{
        setup::tests::opened,
        tests::{hub, scratch, seed},
    },
    recipe::again,
};

#[test]
fn a_weak_mcp_key_is_remade() {
    for weak in ["", "short\n"] {
        let dir = scratch(&format!("weak-key-{}", weak.len()));
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("data/mcp.key"), weak).unwrap();
        seed(&dir, "t1", "");
        let hub = hub(&dir);
        let guess = cooee_core::mcp::token(weak.trim(), "t1");
        assert!(
            hub.token_of("t1", &guess).is_err(),
            "{weak:?} key token accepted"
        );
        let key = fs::read_to_string(dir.join("data/mcp.key")).unwrap();
        assert!(key.trim().len() >= 64);
        let real = cooee_core::mcp::token(key.trim(), "t1");
        assert!(hub.token_of("t1", &real).is_ok());
        fs::remove_dir_all(&dir).ok();
    }
}

#[test]
fn a_connector_with_an_unknown_key_is_neither_started_nor_granted() {
    let (dir, hub) = opened("grant-unread");
    let (data, config) = (dir.join("data"), dir.join("config"));
    let logins = Logins::new(
        Shed::new(Some(&dir.join("no-shed-dir"))),
        Providers::default(),
        &data,
    );
    let token = cooee_core::mcp::token(&hub.areas.grants.mcp_key, "t");
    let pick = "[[mcp]]\nserver = \"files\"\n";
    let bot = "name = \"Ada\"\nagent = \"x\"\n";
    hub.listening("http://127.0.0.1:1".to_owned());
    for on in [true, false] {
        let server = "[[mcp]]\nname = \"files\"\ncommand = \"files-mcp\"\n";
        fs::write(
            config.join("config.toml"),
            format!("{server}enabled = {on}\n"),
        )
        .unwrap();
        for (key, reads) in [("", true), ("tool = [\"read\"]\n", false)] {
            let card = config.join("agents/ada/agent.toml");
            fs::write(card, format!("{bot}{pick}{key}")).unwrap();
            assert_eq!(hub.persona("ada").mcp.len(), 1, "still there to edit");
            let (recipe, _) = again(&hub, &logins, (&data, Some(&config)), "t").unwrap();
            assert_eq!(recipe.mcp.len(), usize::from(reads));
            let launch = hub.mcp_launch(("t", "cooee-t"), &recipe);
            assert_eq!(launch.is_ok(), on || !reads, "{launch:?}");
            let names = launch.map_or(0, |l| l.mcp.len());
            assert_eq!(names, usize::from(on || !reads) + usize::from(on && reads));
            assert_eq!(hub.grant("t", &token, "files").is_ok(), on && reads);
            assert_eq!(hub.granted("t", &token, "files").is_ok(), on && reads);
        }
    }
    fs::remove_dir_all(&dir).ok();
}
