use std::{fs, path::PathBuf};

use super::*;
use crate::{
    Body, Config,
    mcp::{Proposal, card},
};

fn dir(name: &str) -> PathBuf {
    let d = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mcp-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&d).ok();
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_literal_token_in_the_registry_is_refused_at_load_naming_the_key_only() {
    let config = dir("literal").join("config.toml");
    let token = format!("ghp_{}", "z9".repeat(14));
    let refused = |text: &str| {
        fs::write(&config, text).unwrap();
        Config::load(&config).unwrap_err().to_string()
    };
    let e = refused(&format!(
        "[[mcp]]\nname = \"gh\"\ncommand = \"gh-mcp\"\nenv = {{ GH_TOKEN = \"{token}\" }}\n"
    ));
    assert!(
        e.contains("mcp gh: env GH_TOKEN: only a reference") && !e.contains(&token),
        "{e}"
    );
    let e = refused(&format!(
        "[[mcp]]\nname = \"gh\"\ncommand = \"gh-mcp\"\nargs = [\"--token\", \"{token}\"]\n"
    ));
    assert!(
        e.contains("looks like a token") && !e.contains(&token),
        "{e}"
    );
    let e = refused(&format!(
        "[[mcp]]\nname = \"w\"\ntype = \"http\"\nurl = \"https://x/mcp\"\nheaders = {{ Authorization = \"Bearer {token}\" }}\n"
    ));
    assert!(
        e.contains("headers Authorization: only a reference") && !e.contains(&token),
        "{e}"
    );
}

fn sample_proposal(name: &str) -> Proposal {
    Proposal {
        name: name.to_owned(),
        kind: "stdio".to_owned(),
        command: "/bin/fake-mcp".to_owned(),
        args: vec!["--port".to_owned(), "9 9".to_owned()],
        url: String::new(),
        why: format!("  browse the docs{}", "!".repeat(400)),
    }
}

#[test]
fn a_proposal_is_checked_carded_and_added_off_once_approved() {
    let config = dir("propose").join("config.toml");
    fs::write(
        &config,
        "# mine\n\n[[mcp]]\nname = \"fs\"\ncommand = \"fs-mcp\"\n",
    )
    .unwrap();
    let registry = load(Some(&config)).unwrap();
    assert!(
        sample_proposal("fs")
            .checked(&registry)
            .unwrap_err()
            .contains("already")
    );
    let (tool, shown, s) = sample_proposal("web").checked(&registry).unwrap();
    assert!(
        tool.starts_with("add MCP server web (stdio): browse the docs!"),
        "{tool}"
    );
    assert_eq!(
        tool.chars().count(),
        "add MCP server web (stdio): ".len() + 300
    );
    assert_eq!(shown, "/bin/fake-mcp --port '9 9'");
    let item = card(
        (tool, "mcp", shown.clone()),
        &[("approve", "approve"), ("decline", "decline")],
    );
    let Body::Approval { card, options, .. } = &item else {
        panic!("{item:?}")
    };
    assert_eq!(
        (card.form.as_deref(), card.detail.as_deref()),
        (Some("mcp"), Some(shown.as_str()))
    );
    assert_eq!(options.len(), 2);
    assert!(!s.enabled, "a proposal is off");
    let said = add(
        Some(&config),
        Server {
            enabled: true,
            ..s.clone()
        },
    )
    .unwrap();
    assert_eq!(said, "added web, off: turn it on in settings › mcp servers");
    let back = load(Some(&config)).unwrap();
    assert_eq!((back.len(), back[1].enabled), (2, false));
    assert!(fs::read_to_string(&config).unwrap().starts_with("# mine\n"));
    assert!(
        add(Some(&config), s)
            .unwrap_err()
            .contains("already: change it on the Mac")
    );
    let e = edit(Some(&config), |l| {
        l[1].name = "fs".to_owned();
        Ok(String::new())
    });
    assert!(e.unwrap_err().contains("two servers of that name"));
    assert!(edit(None, |_| Ok(String::new())).is_err() && load(None).unwrap().is_empty());
}
