use std::fs;

use serde_json::{Value, json};

use crate::setup::{Mac, NEW, RESTART, SHA, asset, files, release, says, updating};

const PUBLIC: &str = "https://github.com/jirathip-dev/cooee/releases/latest/download/feed.json";

fn feed(mac: &Mac) -> String {
    mac.forge().join("feed.json").display().to_string()
}

#[test]
fn update_check_says_what_it_would_install_and_changes_nothing() {
    let mac = updating("up-check", true, &says(SHA));
    fs::write(mac.home.join("calls.log"), "").unwrap();
    let before = files(&mac.home);
    let out = mac.cooee(&["update", "--check"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        format!(
            "would install {NEW} from {}, restart dev.cooee.cooee and check that port {} answers\n",
            feed(&mac),
            mac.port
        )
    );
    assert_eq!(fs::read_to_string(mac.home.join("calls.log")).unwrap(), "");
    assert_eq!(files(&mac.home), before);
    assert_eq!(
        (mac.prints(".local/bin/cooee"), mac.prints("serving")),
        ("old\n".into(), "old\n".into())
    );
}

#[test]
fn update_installs_the_newest_tagged_release_of_the_local_forge_feed_and_doctor_shows_it() {
    let mac = updating("up-green", true, &says(SHA));
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    let calls = fs::read_to_string(mac.home.join("calls.log")).unwrap();
    assert!(!calls.contains("api.github.com"), "{calls}");
    assert!(calls.contains(RESTART), "{calls}");
    assert_eq!(mac.prints("serving"), format!("cooee {NEW} ({SHA})\n"));
    assert!(!mac.home.join(".local/bin/cooee.new").exists());
    assert!(
        mac.log().ends_with(&format!(" installed {NEW}\n")),
        "{}",
        mac.log()
    );
    let out = mac.cooee(&["doctor"]);
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(&format!(
            "info update: installed 0.1.0, latest {NEW} on stable from {}, last check 0 min ago, auto-update on\n",
            feed(&mac)
        )),
        "{out:?}"
    );
}

#[test]
fn a_pinned_channel_follows_only_its_own_releases() {
    let mac = updating("up-pin", true, &says(SHA));
    mac.settings("update_channel = \"beta\"\n");
    let out = mac.cooee(&["update", "--check"]);
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("would install 9.0.0 from "),
        "{out:?}"
    );
}

#[test]
fn update_on_the_latest_tagged_version_exits_0_and_installs_nothing() {
    let mac = updating("up-none", false, &says(SHA));
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        mac.log().ends_with(" up to date at 0.1.0\n"),
        "{}",
        mac.log()
    );
    assert_eq!(mac.prints(".local/bin/cooee"), "old\n");
    let calls = fs::read_to_string(mac.home.join("calls.log")).unwrap_or_default();
    assert!(!calls.contains(RESTART), "{calls}");
}

#[test]
fn auto_update_off_reads_no_feed_and_installs_nothing() {
    let mac = updating("up-off", true, &says(SHA));
    mac.settings("auto_update = false\n");
    fs::remove_file(mac.forge().join("feed.json")).unwrap();
    fs::write(mac.home.join("calls.log"), "").unwrap();
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("auto-update is off"),
        "{out:?}"
    );
    assert_eq!(fs::read_to_string(mac.home.join("calls.log")).unwrap(), "");
    assert_eq!(mac.prints(".local/bin/cooee"), "old\n");
}

#[test]
fn an_unreachable_feed_exits_1_with_one_line_naming_it() {
    let mac = updating("up-gone", true, &says(SHA));
    fs::remove_file(mac.forge().join("feed.json")).unwrap();
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("cooee: {}: no answer\n", feed(&mac))
    );
    fs::write(mac.config(), format!("port = {}\n", mac.port)).unwrap();
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        format!("cooee: {PUBLIC}: no answer\n")
    );
    fs::write(
        mac.home.join("public-feed.json"),
        json!({ "releases": [{ "version": "0.1.0", "channel": "stable", "assets": {} }] })
            .to_string(),
    )
    .unwrap();
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert!(
        mac.log().ends_with(" up to date at 0.1.0\n"),
        "{}",
        mac.log()
    );
}

fn refused(case: &str, new: &str, tamper: fn(&mut Value), why: &str) -> Mac {
    let mac = updating(case, true, new);
    let name = asset();
    let mut rel = release(NEW, "stable", &mac.forge().join(format!("{name}-{NEW}")));
    tamper(
        rel.get_mut("assets")
            .and_then(|a| a.get_mut(&name))
            .unwrap(),
    );
    mac.feed(&[rel]);
    if case == "up-nokey" {
        fs::write(
            mac.config(),
            format!("port = {}\nupdate_feed = \"{}\"\n", mac.port, feed(&mac)),
        )
        .unwrap();
    }
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{case}: {out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(&format!("{NEW} not installed: ")) && err.contains(why),
        "{case}: {err}"
    );
    let calls = fs::read_to_string(mac.home.join("calls.log")).unwrap_or_default();
    assert!(!calls.contains(RESTART), "{calls}");
    assert_eq!(mac.prints(".local/bin/cooee"), "old\n");
    assert!(!mac.home.join(".local/bin/cooee.new").exists());
    assert_eq!(
        fs::read_to_string(mac.data().join("update.failed")).unwrap(),
        format!("{NEW} by 0.1.0")
    );
    mac
}

#[test]
fn a_build_with_a_bad_checksum_or_signature_or_none_is_never_installed() {
    let name = asset();
    let new = says(SHA);
    refused(
        "up-sum",
        &new,
        |a| a["sha256"] = json!("0".repeat(64)),
        &format!("{name} doesn't match its sha256"),
    );
    refused(
        "up-sig",
        &new,
        |a| a["signature"] = json!(crate::setup::signature(b"another build")),
        &format!("{name}'s signature doesn't verify"),
    );
    refused(
        "up-unsigned",
        &new,
        |a| {
            a.as_object_mut().unwrap().remove("signature");
        },
        &format!("{name} is unsigned"),
    );
    refused(
        "up-nokey",
        &new,
        |_| {},
        "no update key is set, so no build can be verified",
    );
    let other = "cooee 0.3.0 (3333333333333333333333333333333333333333)";
    refused(
        "up-ver",
        &format!("echo \"{other}\""),
        |_| {},
        &format!("its --version names another build: {other}"),
    );
}

#[test]
fn a_new_build_that_does_not_answer_is_rolled_back_and_the_old_one_serves_again() {
    let new = format!("[ \"$1\" = --version ] || exit 1\n{}", says(SHA));
    let mac = updating("up-rollback", true, &new);
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(&format!(
            "{NEW} not installed: the service doesn't answer on port {}; rolled back to the old binary: it serves again",
            mac.port
        )),
        "{err}"
    );
    let calls = fs::read_to_string(mac.home.join("calls.log")).unwrap();
    assert_eq!(calls.matches(RESTART).count(), 2, "{calls}");
    assert_eq!(
        (mac.prints(".local/bin/cooee"), mac.prints("serving")),
        ("old\n".into(), "old\n".into())
    );
    assert_eq!(
        fs::read_to_string(mac.data().join("update.failed")).unwrap(),
        format!("{NEW} by 0.1.0")
    );
    fs::write(mac.home.join("calls.log"), "").unwrap();
    assert!(mac.cooee(&["update"]).status.success());
    assert!(
        mac.log().ends_with(&format!(
            " {NEW} failed to install before: it waits for a newer one\n"
        )),
        "{}",
        mac.log()
    );
    assert!(
        !fs::read_to_string(mac.home.join("calls.log"))
            .unwrap()
            .contains(RESTART)
    );
}
