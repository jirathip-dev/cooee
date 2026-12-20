use std::{fs, net::TcpListener};

use cooee_core::SHED_MIN_PROTOCOL;

use crate::setup::{LAUNCHD, Mac, files, job_file, load_line};

fn assert_jobs_keep_alive_and_repeat(mac: &Mac) {
    let (keep, every) = if LAUNCHD {
        (
            "<key>KeepAlive</key>\n  <true/>",
            "<key>StartInterval</key>\n  <integer>900</integer>",
        )
    } else {
        ("Restart=always", "OnUnitActiveSec=900")
    };
    let serve = fs::read_to_string(job_file(&mac.home, "dev.cooee.cooee", "service")).unwrap();
    assert!(serve.contains(keep), "{serve}");
    let timer = job_file(&mac.home, "dev.cooee.cooee.update", "timer");
    let timer = fs::read_to_string(timer).unwrap();
    assert!(timer.contains(every), "{timer}");
}

fn assert_second_run_skips_every_step(mac: &Mac, chief: &str) {
    let port = mac.port;
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(mac.changes(), Vec::<String>::new());
    for step in [
        &format!("shed protocol {SHED_MIN_PROTOCOL}+"),
        &format!("config {}", mac.config().display()),
        "agents",
        "chief",
        "personas",
        "cooee service dev.cooee.cooee",
        "cooee service dev.cooee.cooee.update",
        &format!("tailscale serve {port}"),
    ] {
        assert!(
            stdout.contains(&format!("{step}: done, skipped\n")),
            "{step} not skipped in {stdout}"
        );
    }
    assert!(
        stdout.contains("pair your phone:\nType the link") && stdout.contains("\ncode  "),
        "{stdout}"
    );
    assert_eq!(fs::read_to_string(mac.chief()).unwrap(), chief);
    assert!(
        !persona(mac, "writer").exists(),
        "a removed persona stays removed"
    );
}

fn persona(mac: &Mac, id: &str) -> std::path::PathBuf {
    mac.config()
        .with_file_name(format!("agents/{id}/agent.toml"))
}

fn agent_toml(mac: &Mac, id: &str) -> toml::Table {
    toml::from_str(&fs::read_to_string(persona(mac, id)).unwrap()).unwrap()
}

fn assert_starter_pack(mac: &Mac) {
    let chief = agent_toml(mac, "chief");
    assert_eq!(
        chief
            .get("heartbeat")
            .and_then(|h| h.get("on"))
            .and_then(toml::Value::as_bool),
        Some(true),
        "{chief:?}"
    );
    for id in ["chief", "researcher", "planner", "writer"] {
        let a = agent_toml(mac, id);
        assert_eq!(
            a.get("agent").and_then(toml::Value::as_str),
            Some("claude-acp"),
            "{id}: {a:?}"
        );
        assert_eq!(
            a.get("cards").and_then(toml::Value::as_str),
            Some("show"),
            "{id}: {a:?}"
        );
        let text = fs::read_to_string(persona(mac, id)).unwrap();
        let parsed: cooee_core::agents::Agent = toml::from_str(&text).unwrap();
        assert!(parsed.consolidate.unwrap_or_default().on, "{id}: {a:?}");
        let home = persona(mac, id);
        let instructions = fs::read_to_string(home.with_file_name("INSTRUCTIONS.md")).unwrap();
        assert!(!instructions.trim().is_empty(), "{id}: no role prompt");
    }
    let researcher = agent_toml(mac, "researcher");
    let servers: Vec<&str> = researcher
        .get("mcp")
        .and_then(toml::Value::as_array)
        .unwrap()
        .iter()
        .map(|p| p.get("server").and_then(toml::Value::as_str).unwrap())
        .collect();
    assert_eq!(servers, ["search", "fetch"]);
    assert!(!persona(mac, "coder").exists());
    assert!(!persona(mac, "orchestrator").exists());
}

#[test]
fn a_fresh_machine_runs_every_step_once_in_order_and_a_second_run_skips_them() {
    let mac = Mac::new("su-fresh", true);
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    let port = mac.port;
    assert_eq!(
        mac.changes(),
        [
            "shed agents add claude-acp".to_owned(),
            load_line(&mac.home, "dev.cooee.cooee", "service"),
            load_line(&mac.home, "dev.cooee.cooee.update", "timer"),
            format!("tailscale serve --bg --https={port} http://127.0.0.1:{port}"),
        ]
    );
    let ignore = fs::read_to_string(mac.config().with_file_name(".gitignore")).unwrap();
    assert!(ignore.lines().any(|l| l == "secrets/"), "{ignore}");
    let config = fs::read_to_string(mac.config()).unwrap();
    assert_eq!(
        config,
        format!("port = {port}\nallowed_hosts = [\"mac.tailnet.example\"]\n")
    );
    assert!(!stdout.contains("roots"), "{stdout}");
    assert_jobs_keep_alive_and_repeat(&mac);
    assert_starter_pack(&mac);
    fs::remove_dir_all(persona(&mac, "writer").parent().unwrap()).unwrap();
    let chief = fs::read_to_string(mac.chief()).unwrap();
    assert!(
        chief.contains("role = \"chief\"") && chief.contains("agent = \"claude-acp\""),
        "{chief}"
    );
    assert!(
        stdout.contains("doctor:\nok   service dev.cooee.cooee loaded")
            && stdout.contains(&format!(
                "link  https://mac.tailnet.example:{port}/pair?code="
            )),
        "{stdout}"
    );

    assert_second_run_skips_every_step(&mac, &chief);
}

#[test]
fn the_owner_picks_the_starter_personas_and_a_coding_persona_only_when_asked() {
    let mac = Mac::new("su-pack", true);
    let out = mac.cooee_typing(
        &[
            "setup",
            "--port",
            &mac.port.to_string(),
            "--chief-agent",
            "claude-acp",
        ],
        Some("\n\n2 4\ny\n"),
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert!(
        stdout.contains("starter personas:  1 Chief   2 Researcher   3 Planner   4 Writer"),
        "{stdout}"
    );
    assert!(stdout.contains("chief: not picked, skipped"), "{stdout}");
    for (id, made) in [
        ("chief", false),
        ("planner", false),
        ("researcher", true),
        ("writer", true),
        ("coder", true),
    ] {
        assert_eq!(persona(&mac, id).exists(), made, "{id}: {stdout}");
    }
    assert_eq!(
        agent_toml(&mac, "coder")["agent"].as_str(),
        Some("claude-acp")
    );
}

#[test]
fn a_setup_with_a_persona_gets_no_starter_pack() {
    let mac = Mac::new("su-pack-old", true);
    let old = persona(&mac, "kai");
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, "name = \"Kai\"\nagent = \"claude-acp\"\n").unwrap();
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("personas: done, skipped\n"), "{stdout}");
    for id in ["researcher", "planner", "writer", "coder"] {
        assert!(!persona(&mac, id).exists(), "{id}: {stdout}");
    }
}

#[test]
fn yes_with_no_chief_and_no_picks_fails_before_any_step_and_changes_nothing() {
    let mac = Mac::new("su-chief-yes", true);
    let before = files(&mac.home);
    let out = mac.cooee(&["setup", "--port", &mac.port.to_string(), "--yes"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("there is no Chief yet and --yes can't pick for you: add --chief-agent <id>\nnothing was changed"),
        "{stderr}"
    );
    assert_eq!(files(&mac.home), before);
    assert_eq!(mac.changes(), Vec::<String>::new());
}

#[test]
fn yes_with_a_config_that_will_not_load_fails_before_any_step_and_changes_nothing() {
    let mac = Mac::new("su-chief-bad-config", true);
    fs::create_dir_all(mac.config().parent().unwrap()).unwrap();
    fs::write(mac.config(), "port = \"not a port\"\n").unwrap();
    let before = files(&mac.home);
    let out = mac.cooee(&["setup", "--port", &mac.port.to_string(), "--yes"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("\nnothing was changed"), "{stderr}");
    assert!(!stderr.contains("there is no Chief yet"), "{stderr}");
    assert_eq!(files(&mac.home), before);
    assert_eq!(mac.changes(), Vec::<String>::new());
}

#[test]
fn dry_run_writes_nothing_and_prints_every_command() {
    let mac = Mac::new("su-dry", true);
    let mut want = files(&mac.home);
    let out = mac.setup(&["--dry-run", "--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(mac.changes(), Vec::<String>::new());
    want.push("calls.log".to_owned());
    want.sort();
    assert_eq!(files(&mac.home), want);
    let port = mac.port;
    for line in [
        format!("would write {}:\nport = {port}\n", mac.config().display()),
        "would run: shed agents add claude-acp".to_owned(),
        format!(
            "would write {}",
            job_file(&mac.home, "dev.cooee.cooee", "service").display()
        ),
        format!("would run: tailscale serve --bg --https={port} http://127.0.0.1:{port}"),
        "would run: cooee doctor, then cooee pair".to_owned(),
    ] {
        assert!(stdout.contains(&line), "{line} not in {stdout}");
    }
}

#[test]
fn a_tailnet_url_answering_405_on_get_pair_passes_doctor() {
    let mac = Mac::new("su-405", true);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    fs::write(
        mac.home.join("tailnet"),
        server.local_addr().unwrap().to_string(),
    )
    .unwrap();
    std::thread::spawn(move || {
        for mut conn in server.incoming().flatten() {
            let mut buf = [0; 4096];
            std::io::Read::read(&mut conn, &mut buf).unwrap();
            std::io::Write::write_all(
                &mut conn,
                b"HTTP/1.1 405 Method Not Allowed\r\nallow: POST\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            )
            .unwrap();
        }
    });
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    let port = mac.port;
    assert!(
        stdout.contains(&format!(
            "ok   https://mac.tailnet.example:{port}/ (else: tailscale serve --bg --https={port} http://127.0.0.1:{port})"
        )),
        "{stdout}"
    );
}

#[test]
fn a_doctor_failure_stops_with_its_fix() {
    let mac = Mac::new("su-doctor", true);
    let unused = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    fs::write(mac.home.join("tailnet"), unused.to_string()).unwrap();
    let out = mac.setup(&["--yes"]);
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let port = mac.port;
    let fail = format!(
        "FAIL https://mac.tailnet.example:{port}/ (else: tailscale serve --bg --https={port} http://127.0.0.1:{port})"
    );
    assert!(
        stderr.contains(&format!("doctor: 1 check(s) failed:\n{fail}\n")),
        "{stderr}"
    );
    assert!(!stdout.contains("code  "), "{stdout}");
}
