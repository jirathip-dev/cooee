use super::{decide, fetch::names, held, locate, probe};

#[test]
fn only_a_newer_tagged_version_that_never_failed_is_installed() {
    assert_eq!(decide("0.1.0", None, "0.10.0"), Ok(()));
    assert_eq!(decide("0.1.0", Some("0.2.0 by 0.0.9"), "v0.2.0"), Ok(()));
    assert_eq!(
        decide("0.2.0", None, "0.1.9"),
        Err("up to date at 0.2.0".to_owned())
    );
    assert!(
        decide("0.1.0", Some("0.2.0 by 0.1.0"), "0.2.0")
            .is_err_and(|e| e.contains("failed to install before"))
    );
}

#[test]
fn an_asset_url_is_read_beside_its_feed_unless_absolute() {
    assert_eq!(locate("/srv/rel/feed.json", "a"), "/srv/rel/a");
    assert_eq!(locate("https://x/r/feed.json", "a"), "https://x/r/a");
    assert_eq!(locate("https://x/r/feed.json", "/b"), "/b");
    assert_eq!(locate("/srv/feed.json", "https://y/a"), "https://y/a");
}

#[test]
fn a_build_names_the_feed_version_with_or_without_a_leading_v() {
    assert!(names("cooee 0.2.0 (2222)", "v0.2.0"));
    assert!(names("cooee v0.2.0\n", "0.2.0"));
    assert!(names("cooee 0.2.0", "0.2.0"));
    assert!(!names("cooee 0.3.0 (3333)", "v0.2.0"));
    assert!(
        !names("cooee main", "main"),
        "an untagged version names nothing"
    );
    assert!(!names("", "0.2.0"));
}

#[test]
fn auto_update_off_holds_back_only_the_scheduled_run() {
    assert!(
        held(false, false, false),
        "the timer's run, with no terminal"
    );
    assert!(
        !held(false, false, true),
        "`cooee update` typed at a terminal"
    );
    assert!(!held(false, true, false), "`cooee update --check`");
    assert!(!held(true, false, false));
}

#[test]
fn the_health_check_fails_on_an_error_status() {
    let probe = probe(4747);
    assert!(probe.contains(&"-sf".to_owned()), "{probe:?}");
    assert_eq!(
        probe.last().map(String::as_str),
        Some("http://127.0.0.1:4747/api/v1/health")
    );
}
