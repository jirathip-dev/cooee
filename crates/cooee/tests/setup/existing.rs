use std::fs;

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
