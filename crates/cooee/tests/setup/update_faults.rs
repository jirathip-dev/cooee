//! `cooee update` when something goes wrong besides the release's checks: a `v`-tagged feed version, a build that
//! answers 500, this Mac's own files, and `auto_update = false` with a run that isn't the timer's.

use std::fs;

use crate::setup::{Mac, NEW, RESTART, SHA, asset, release, says, updating};

fn built(mac: &Mac) -> std::path::PathBuf {
    mac.forge().join(format!("{}-{NEW}", asset()))
}

#[test]
fn a_feed_version_with_a_leading_v_installs_the_build_that_names_it_without() {
    let mac = updating("up-v", false, &says(SHA));
    mac.feed(&[release(&format!("v{NEW}"), "stable", &built(&mac))]);
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(mac.prints("serving"), format!("cooee {NEW} ({SHA})\n"));
    assert!(!mac.data().join("update.failed").exists());
}

#[test]
fn a_build_whose_health_check_answers_500_is_rolled_back() {
    let mac = updating("up-500", true, &says(SHA));
    fs::write(mac.home.join("sick"), "").unwrap();
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("rolled back to the old binary"), "{err}");
    assert_eq!(mac.prints(".local/bin/cooee"), "old\n");
    let calls = fs::read_to_string(mac.home.join("calls.log")).unwrap();
    assert_eq!(calls.matches(RESTART).count(), 2, "{calls}");
}

#[test]
fn a_local_file_error_leaves_no_new_build_behind_and_the_release_is_tried_again() {
    let mac = updating("up-local", true, &says(SHA));
    let old = mac.home.join(".local/bin/cooee.old");
    fs::create_dir_all(&old).unwrap();
    let out = mac.cooee(&["update"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(&format!("{NEW} not installed: keeping ")),
        "{err}"
    );
    assert!(!mac.home.join(".local/bin/cooee.new").exists());
    assert!(!mac.data().join("update.failed").exists());
    assert_eq!(mac.prints(".local/bin/cooee"), "old\n");
    fs::remove_dir(&old).unwrap();
    let out = mac.cooee(&["update"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(mac.prints("serving"), format!("cooee {NEW} ({SHA})\n"));
}

#[test]
fn auto_update_off_still_lets_update_check_read_the_feed() {
    let mac = updating("up-off-check", true, &says(SHA));
    mac.settings("auto_update = false\n");
    let out = mac.cooee(&["update", "--check"]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        said.starts_with(&format!("would install {NEW} from ")),
        "{said}"
    );
}
