use std::{
    fs,
    os::unix::fs::symlink,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use crate::setup::Mac;

#[test]
fn an_existing_config_keeps_its_keys() {
    let mac = Mac::new("su-keep", true);
    let old = format!(
        "port = {}\nroots = [\"/srv/code\"]\ntheme = \"farm\"\n\n[[plugins]]\nname = \"board\"\nlabel = \"Board\"\n\
         url = \"http://127.0.0.1:1\"\nmodule = \"/tab.js\"\ntoken = \"0123456789abcdef\"\n",
        mac.port
    );
    fs::create_dir_all(mac.config().parent().unwrap()).unwrap();
    fs::write(mac.config(), &old).unwrap();
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    let config = fs::read_to_string(mac.config()).unwrap();
    assert_eq!(
        config,
        format!("allowed_hosts = [\"mac.tailnet.example\"]\n{old}")
    );
    assert!(
        stdout.contains("adding allowed_hosts = [\"mac.tailnet.example\"]\n"),
        "{stdout}"
    );

    let out = mac.cooee(&["setup", "--yes", "--port", "1"]);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(&format!("says port = {}", mac.port)),
        "{out:?}"
    );
    assert_eq!(
        fs::read_to_string(mac.config()).unwrap(),
        format!("allowed_hosts = [\"mac.tailnet.example\"]\n{old}")
    );
}

#[test]
fn setup_on_a_mac_whose_app_ran_the_server_reuses_its_config_and_data() {
    let mac = Mac::new("su-app", true);
    for item in ["com.jirathip.cooee.serve", "com.jirathip.cooee.shed"] {
        fs::write(mac.home.join(format!("loaded-{item}")), "").unwrap();
    }
    let kept = format!(
        "roots = [\"~/Projects\"]\nport = {}\nallowed_hosts = [\"mac.tailnet.example\"]\n",
        mac.port
    );
    fs::create_dir_all(mac.config().parent().unwrap()).unwrap();
    fs::write(
        mac.config(),
        format!("shed = \"/Applications/Cooee.app/Contents/Helpers/shed\"\n{kept}"),
    )
    .unwrap();
    fs::create_dir_all(mac.data()).unwrap();
    let hash = "ab".repeat(32);
    let devices = format!(
        r#"{{"devices":[{{"id":"abababab","label":"iPhone","hash":"{hash}","created":1,"used":1}}]}}"#
    );
    fs::write(mac.data().join("devices.json"), devices).unwrap();
    let out = mac.setup(&["--yes"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert!(
        stdout.contains("adding shed from PATH, not the old Mac app's\n"),
        "{stdout}"
    );
    let config = fs::read_to_string(mac.config()).unwrap();
    assert_eq!(config, kept);
    let listed = mac.cooee(&["devices"]);
    let listed = String::from_utf8_lossy(&listed.stdout);
    assert!(
        listed.contains("abababab") && listed.contains("iPhone"),
        "{listed}"
    );
    assert!(mac.home.join("loaded-dev.cooee.cooee").exists());
    assert!(mac.setup(&["--yes"]).status.success());
    assert_eq!(fs::read_to_string(mac.config()).unwrap(), config);
}

#[test]
fn doctor_warns_when_both_the_cli_and_the_mac_app_are_installed() {
    let mac = Mac::new("su-both", true);
    let doctor = |mac: &Mac| {
        let out = mac.cooee(&["doctor", "--config", &mac.config().display().to_string()]);
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    fs::create_dir_all(mac.config().parent().unwrap()).unwrap();
    fs::write(mac.config(), format!("port = {}\n", mac.port)).unwrap();
    fs::write(mac.home.join("loaded-dev.cooee.cooee"), "").unwrap();
    assert!(!doctor(&mac).contains("warn both"));
    fs::write(mac.home.join("loaded-com.jirathip.cooee.serve"), "").unwrap();
    let stdout = doctor(&mac);
    assert!(
        stdout.contains(
            "ok   service dev.cooee.cooee loaded (else: cooee install)\nwarn both dev.cooee.cooee and the Mac \
             app's login items (com.jirathip.cooee.serve) are installed: two servers on one Mac\n"
        ),
        "{stdout}"
    );
}

#[test]
fn setup_never_writes_over_a_bot_or_a_config_it_cannot_read() {
    let mac = Mac::new("su-unread", true);
    let writer = mac.config().with_file_name("agents/writer/agent.toml");
    fs::create_dir_all(writer.parent().unwrap()).unwrap();
    fs::write(&writer, "name = \"Mine\"\nagent = \n").unwrap();
    let out = mac.setup(&["--yes"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && stderr.contains("agents/writer is there already"),
        "{out:?}"
    );
    let kept = fs::read_to_string(&writer).unwrap();
    assert_eq!(kept, "name = \"Mine\"\nagent = \n");
    let bots = ["chief", "researcher", "planner", "writer"];
    let bot = |id: &str| mac.config().with_file_name(format!("agents/{id}"));
    assert!(bots[..3].iter().all(|id| !bot(id).exists()), "{out:?}");
    fs::rename(bot("writer"), bot("mine")).unwrap();
    let out = mac.setup(&["--yes"]);
    assert!(out.status.success(), "{out:?}");
    assert!(bots.iter().all(|id| bot(id).join("agent.toml").exists()));
    assert_eq!(
        fs::read_to_string(bot("mine").join("agent.toml")).unwrap(),
        kept
    );

    let old = b"port = 1 # caf\xe9\n";
    fs::write(mac.config(), old).unwrap();
    let out = mac.setup(&["--yes"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && stderr.contains("config.toml"),
        "{out:?}"
    );
    assert_eq!(fs::read(mac.config()).unwrap(), old);
}

#[test]
fn install_makes_a_config_only_where_there_is_none() {
    let mac = Mac::new("su-install", true);
    let port = mac.port.to_string();
    let config = mac.config();
    let install = || {
        let out = mac.cooee(&["install", "--port", &port]);
        let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
        (out.status.success(), stderr)
    };
    let target = mac.home.join("dotfiles/config.toml");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    symlink(&target, &config).unwrap();
    let (done, stderr) = install();
    assert!(
        !done && stderr.contains("config.toml: a link to a file that isn't there"),
        "{stderr}"
    );
    assert!(!target.exists());
    assert_eq!(fs::read_link(&config).unwrap(), target);
    assert!(!mac.home.join("loaded-dev.cooee.cooee").exists());

    let mine = format!("port = {port}\n");
    fs::write(&target, &mine).unwrap();
    let (done, stderr) = install();
    assert!(done, "{stderr}");
    assert_eq!(fs::read_to_string(&target).unwrap(), mine);

    fs::remove_file(&config).unwrap();
    let (done, stderr) = install();
    assert!(done, "{stderr}");
    let made = fs::read_to_string(&config).unwrap();
    assert!(made.starts_with(&mine), "{made}");
}

#[test]
fn a_starter_bot_is_on_the_owners_agent_from_the_moment_it_is_there() {
    let mac = Mac::new("su-pack-whole", true);
    let bots = ["researcher", "planner", "writer"];
    let files = bots.map(|id| {
        mac.config()
            .with_file_name(format!("agents/{id}/agent.toml"))
    });
    let port = mac.port.to_string();
    let args = ["setup", "--port", &port, "--chief-agent", "zeta-acp"];
    let done = &AtomicBool::new(false);
    let first = thread::scope(|s| {
        let seen = files.each_ref().map(|file| {
            s.spawn(move || {
                while !done.load(Ordering::Relaxed) {
                    if let Ok(text) = fs::read_to_string(file) {
                        return text;
                    }
                    thread::yield_now();
                }
                fs::read_to_string(file).unwrap_or_default()
            })
        });
        let out = mac.cooee_typing(&args, Some("\n\n2 3 4\n\n"));
        done.store(true, Ordering::Relaxed);
        assert!(out.status.success(), "{out:?}");
        seen.map(|s| s.join().unwrap())
    });
    for (file, first) in files.iter().zip(first) {
        assert!(first.contains("agent = \"zeta-acp\""), "{first}");
        assert_eq!(fs::read_to_string(file).unwrap(), first);
    }
}
