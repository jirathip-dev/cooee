mod proxy;
mod registry;

use super::{save::with_tables, *};

#[test]
fn a_pick_with_no_tools_allows_every_tool_and_names_are_variables() {
    let all = Pick {
        server: "gh".to_owned(),
        tools: None,
        account: None,
    };
    let some = Pick {
        tools: Some(vec!["read".to_owned()]),
        ..all.clone()
    };
    assert!(all.allows("write") && some.allows("read") && !some.allows("write"));
    assert!(var("FLIGHTS_KEY") && var("_x1"));
    assert!(!var("") && !var("1X") && !var("A-B"));
    assert!(allowed(&some, ("gh", "read")).is_ok());
    let e = allowed(&some, ("gh", "write")).unwrap_err();
    assert_eq!(
        e,
        "tool write isn't allowed in this thread (its profile's tools for gh)"
    );
}

#[test]
fn a_new_pick_that_names_no_tools_keeps_its_servers_old_limit() {
    let pick = |server: &str, account: &str, tools: Option<&[&str]>| Pick {
        server: server.to_owned(),
        account: Some(account.to_owned()),
        tools: tools.map(|t| t.iter().map(|&t| t.to_owned()).collect()),
    };
    let had = [
        pick("gh", "open", None),
        pick("gh", "work", Some(&["read"])),
        pick("mail", "work", Some(&[])),
    ];
    let tools = |p: Pick| p.within(&had).tools;
    let read = Some(vec!["read".to_owned()]);
    assert_eq!(tools(pick("gh", "work", None)), read);
    assert_eq!(tools(pick("gh", "other", None)), read, "a changed account");
    assert_eq!(tools(pick("gh", "open", None)), None, "never limited");
    assert_eq!(tools(pick("mail", "work", None)), Some(Vec::new()));
    assert_eq!(tools(pick("web", "work", None)), None, "a new server");
    let named = tools(pick("gh", "work", Some(&["write"])));
    assert_eq!(named, Some(vec!["write".to_owned()]));
}

fn server(text: &str) -> Result<(), String> {
    toml::from_str::<Server>(&format!("name = \"gh\"\n{text}"))
        .map_err(|e| e.to_string())?
        .check()
}

#[test]
fn only_references_pass_and_an_error_never_shows_the_value() {
    assert_eq!(
        server("command = \"gh-mcp\"\nenv = { T = \"secret:GH\", H = \"env:HOME\" }"),
        Ok(())
    );
    assert_eq!(
        server(
            "type = \"http\"\nurl = \"https://x/mcp\"\nheaders = { Authorization = \"secret:X\" }"
        ),
        Ok(())
    );
    let token = format!("ghp_{}", "a1".repeat(12));
    for bad in [
        format!("command = \"x\"\nenv = {{ T = \"{token}\" }}"),
        "command = \"x\"\nenv = { T = \"plain\" }".to_owned(),
        format!("command = \"x\"\nargs = [\"--token\", \"{token}\"]"),
        format!("type = \"http\"\nurl = \"https://x/?token={token}\""),
        format!("type = \"http\"\nurl = \"https://x\"\nheaders = {{ A = \"Bearer {token}\" }}"),
    ] {
        let e = server(&bad).unwrap_err();
        assert!(!e.contains(&token) && !e.contains("plain"), "{e}");
    }
    assert!(server("").is_err() && server("type = \"ws\"\nurl = \"https://x\"").is_err());
    assert!(
        toml::from_str::<Server>("name = \"cooee\"\ncommand = \"x\"")
            .unwrap()
            .check()
            .is_err()
    );
}

#[test]
fn saving_keeps_every_other_line_and_reads_back() {
    #[derive(Deserialize)]
    struct Back {
        mcp: Vec<Server>,
    }
    let text = "# mine\nport = 1\n\n[[mcp]]\nname = \"old\"\ncommand = \"o\"\n[mcp.env]\nA = \"env:A\"\n\n[[providers]]\nname = \"x\"\n";
    let s = Server {
        name: "gh".to_owned(),
        kind: "stdio".to_owned(),
        command: "gh mcp".to_owned(),
        args: vec!["a b".to_owned()],
        url: String::new(),
        env: BTreeMap::from([("T".to_owned(), "secret:GH".to_owned())]),
        enabled: false,
        ..Server::default()
    };
    let out = with_tables(text, &[s.toml()]).unwrap();
    assert!(
        out.starts_with("# mine\nport = 1\n\n[[providers]]\nname = \"x\"\n\n[[mcp]]\n"),
        "{out}"
    );
    let back: Back = toml::from_str(&out.replace("[[providers]]\nname = \"x\"", "")).unwrap();
    assert_eq!(back.mcp, [s]);
}

#[test]
fn saving_reads_the_config_as_toml_not_line_by_line() {
    let text = "note = \"\"\"\n[[mcp]]\nnot a table\n\"\"\"\n# servers\n[[mcp]]\nname = \"spaced\"\n[[ mcp ]]\nname = \"also\"\n[providers.x]\ny = 1\n";
    let out = with_tables(text, &["name = \"new\"".to_owned()]).unwrap();
    let doc: toml::Table = toml::from_str(&out).unwrap();
    assert_eq!(
        doc["note"].as_str(),
        Some("[[mcp]]\nnot a table\n"),
        "a string is kept whole"
    );
    let names: Vec<&str> = doc["mcp"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["new"], "{out}");
    assert!(
        out.contains("\n# servers\n[[mcp]]\nname = \"new\""),
        "a note above the servers stays: {out}"
    );
    assert_eq!(doc["providers"]["x"]["y"].as_integer(), Some(1));
    let inline = with_tables("mcp = [{ name = \"old\" }]\nport = 1\n", &[]).unwrap();
    assert_eq!(inline, "port = 1\n");
    assert!(
        with_tables("port = = 1", &[]).is_err(),
        "a broken file isn't rewritten"
    );
}

#[test]
fn the_three_sources_are_told_apart_and_saved_back() {
    #[derive(Deserialize)]
    struct Back {
        mcp: Vec<Server>,
    }
    let text = r#"
[[mcp]]
name = "files"
command = "files-mcp"
env = { T = "secret:F" }

[[mcp]]
name = "linear"
catalogue = true
enabled = false

[[mcp]]
name = "mine"
type = "sse"
url = "https://mcp.mine.example/sse"
auth = "oauth"
issuer = "https://auth.mine.example"
read = ["look"]
"#;
    let list = toml::from_str::<Back>(text).unwrap().mcp;
    check(&list).unwrap();
    assert!(matches!(
        list[0].source(),
        Ok(Source::Command {
            command: "files-mcp",
            ..
        })
    ));
    let Ok(Source::Catalogue(e)) = list[1].source() else {
        panic!("{:?}", list[1].source())
    };
    assert_eq!(e.label, "Linear");
    let Ok(Source::Typed {
        url,
        transport,
        auth,
        read,
        ..
    }) = list[2].source()
    else {
        panic!("{:?}", list[2].source())
    };
    assert_eq!(
        (url.as_str(), transport),
        ("https://mcp.mine.example/sse", Transport::Sse)
    );
    assert!(
        matches!(auth, Auth::OAuth { issuer: Some(i), .. } if i.as_str() == "https://auth.mine.example")
    );
    assert_eq!(read, ["look"]);
    let saved = with_tables("", &list.iter().map(Server::toml).collect::<Vec<_>>()).unwrap();
    assert_eq!(toml::from_str::<Back>(&saved).unwrap().mcp, list);
}

#[test]
fn a_server_with_the_wrong_fields_for_its_source_is_refused() {
    for (bad, says) in [
        ("command = \"x\"\nread = [\"a\"]", "a stdio server"),
        ("command = \"x\"\nauth = \"token\"", "a stdio server"),
        (
            "catalogue = true\nurl = \"https://x\"",
            "only `name`, `catalogue`",
        ),
        (
            "type = \"http\"\nurl = \"https://x\"\nauth = \"oauth\"",
            "needs its issuer",
        ),
        (
            "type = \"http\"\nurl = \"http://mcp.example/mcp\"",
            "isn't an https URL",
        ),
    ] {
        let e = server(bad).unwrap_err();
        assert!(e.contains(says), "{bad}: {e}");
    }
    let e = toml::from_str::<Server>("name = \"nope\"\ncatalogue = true")
        .unwrap()
        .check();
    assert_eq!(
        e,
        Err("mcp nope: no catalogue entry is named nope".to_owned())
    );
    assert!(server("type = \"http\"\nurl = \"http://127.0.0.1:9/mcp\"").is_ok());
}

#[test]
fn a_weak_mcp_key_is_made_again_and_a_kept_one_is_read_as_stored() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mcp-key-{}", std::process::id())),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mcp.key");
    for bad in ["", "\n", "short"] {
        std::fs::write(&path, bad).unwrap();
        let k = super::key(&path).unwrap();
        assert_eq!(k.len(), 64, "{bad:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), k, "it is saved");
        assert_eq!(super::key(&path).unwrap(), k, "and kept");
    }
    let older = format!("{}\n", "a".repeat(64));
    std::fs::write(&path, &older).unwrap();
    assert_eq!(super::key(&path).unwrap(), older);
    std::fs::remove_file(&path).unwrap();
    let made: Vec<String> = std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|_| s.spawn(|| super::key(&path).unwrap()))
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(made.iter().all(|k| *k == made[0]), "{made:?}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), made[0]);
    assert_eq!(mode(&crate::lock_of(&path)), 0o600);
}

fn mode(path: &std::path::Path) -> u32 {
    let meta = std::fs::metadata(path).unwrap();
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o777
}

#[test]
fn an_older_wide_mcp_key_lock_is_made_owner_only_and_a_sibling_has_its_own() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-mcp-lock-{}", std::process::id())),
    );
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mcp.key");
    let lock = crate::lock_of(&path);
    assert_eq!(lock, dir.join("mcp.key.lock"));
    assert_ne!(lock, crate::lock_of(&dir.join("mcp.other")));
    std::fs::write(&lock, "").unwrap();
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(mode(&lock), 0o644);
    super::key(&path).unwrap();
    assert_eq!(mode(&lock), 0o600);
}
