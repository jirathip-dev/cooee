//! Unit and mock-GitHub-API tests for version/SHA comparison, checksum verification,
//! tar path validation, and release discovery.

use std::path::{Path, PathBuf};

use axum::{Json, Router, extract::Path as AxumPath, http::StatusCode, routing::get};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::verify::{verify_sha256sums_bytes, verify_sha256sums_file};
use super::{
    BuildInfo, CheckOutcome, CommitRelation, GitHubAsset, GitHubRelease, UpdateComparison,
    UpdateState, UpdaterConfig, check_for_update, collect_desktop_releases, compare_release,
    current_app_bundle_path, extract_build_sha, is_hex_sha, macos_app_asset_name, parse_semver,
    parse_sha256sums, sha256_hex, shas_match, should_run_startup_update_check,
    validate_tar_entries,
};

fn build_info(version: &str, sha: Option<&str>, tag: Option<&str>, ts: Option<i64>) -> BuildInfo {
    BuildInfo {
        version: version.to_owned(),
        commit_sha: sha.map(str::to_owned),
        build_tag: tag.map(str::to_owned),
        commit_timestamp: ts,
    }
}

#[test]
fn semver_parsing_and_ordering() {
    let v010 = parse_semver("v0.1.0");
    let v011 = parse_semver("0.1.1");
    let v020_rc1 = parse_semver("v0.2.0-rc.1");
    let v020 = parse_semver("v0.2.0+build42");
    assert!(v010.is_some() && v011.is_some() && v020_rc1.is_some() && v020.is_some());
    assert!(v010 < v011);
    assert!(v011 < v020_rc1);
    assert!(v020_rc1 < v020);
    assert!(parse_semver("build-abc1234").is_none());
    assert!(parse_semver("v1.2").is_none());
    assert!(parse_semver("v1.2.3-").is_none());
}

#[test]
fn sha_helpers_validate_and_match_prefixes() {
    assert!(is_hex_sha("abc1234"));
    assert!(is_hex_sha("0123456789abcdef0123456789abcdef01234567"));
    assert!(!is_hex_sha("abc123"));
    assert!(!is_hex_sha("zzzzzzz"));

    assert_eq!(extract_build_sha("build-abc1234"), Some("abc1234"));
    assert_eq!(extract_build_sha("build-staging-abc1234"), None);
    assert_eq!(extract_build_sha("v0.2.0"), None);

    assert!(shas_match(
        "ABC1234567890abcdef1234567890abcdef12345",
        "abc1234"
    ));
    assert!(!shas_match("abc1234", "def5678"));
}

#[test]
fn compare_release_uses_commit_ancestry() {
    let cur = build_info(
        "0.2.0",
        Some("1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        Some("build-1111111"),
        Some(200),
    );
    assert_eq!(
        compare_release(
            &cur,
            "build-1111111",
            None,
            Some(CommitRelation::Ahead),
            None
        ),
        UpdateComparison::UpToDate
    );
    assert_eq!(
        compare_release(
            &cur,
            "build-2222222",
            None,
            Some(CommitRelation::Ahead),
            None
        ),
        UpdateComparison::UpdateAvailable
    );
    assert_eq!(
        compare_release(
            &cur,
            "build-0000000",
            None,
            Some(CommitRelation::Behind),
            None
        ),
        UpdateComparison::UpToDate
    );
    assert_eq!(
        compare_release(
            &cur,
            "build-3333333",
            None,
            Some(CommitRelation::Diverged),
            None
        ),
        UpdateComparison::UpToDate
    );
}

#[test]
fn compare_release_uses_semver_and_timestamp_fallback() {
    let cur = build_info(
        "0.2.0",
        Some("1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
        Some("build-1111111"),
        Some(200),
    );
    assert_eq!(
        compare_release(&cur, "v0.3.0", None, Some(CommitRelation::Diverged), None),
        UpdateComparison::UpdateAvailable
    );
    assert_eq!(
        compare_release(&cur, "v0.1.9", None, None, None),
        UpdateComparison::UpToDate
    );
    assert_eq!(
        compare_release(&cur, "build-4444444", None, None, Some(250)),
        UpdateComparison::UpdateAvailable
    );
    assert_eq!(
        compare_release(&cur, "build-4444444", None, None, Some(150)),
        UpdateComparison::UpToDate
    );
}

#[test]
fn sha256sums_parsing_and_verification() {
    let payload = b"cooee desktop archive payload";
    let digest = sha256_hex(payload);
    let sums = format!(
        "{digest}  Cooee-v0.2.0-aarch64.app.tar.gz\n\
         {digest} *./Cooee-v0.2.0-aarch64.dmg\n\
         not-a-valid-line\n"
    );
    let parsed = parse_sha256sums(&sums);
    assert_eq!(parsed.len(), 2);
    assert!(verify_sha256sums_bytes(&sums, "Cooee-v0.2.0-aarch64.app.tar.gz", payload).is_ok());
    assert!(verify_sha256sums_bytes(&sums, "Cooee-v0.2.0-aarch64.dmg", payload).is_ok());
    assert!(
        verify_sha256sums_bytes(&sums, "Cooee-v0.2.0-aarch64.app.tar.gz", b"tampered").is_err()
    );
    assert!(verify_sha256sums_bytes(&sums, "missing.tar.gz", payload).is_err());

    let tmp = std::env::temp_dir().join(format!("cooee-sha-test-{}.bin", std::process::id()));
    assert!(std::fs::write(&tmp, payload).is_ok());
    assert!(verify_sha256sums_file(&sums, "Cooee-v0.2.0-aarch64.app.tar.gz", &tmp).is_ok());
    drop(std::fs::remove_file(&tmp));
}

#[test]
fn tar_entry_validation_rejects_traversal_and_stray_paths() {
    let ok_listing = "\
Cooee.app/
Cooee.app/Contents/
Cooee.app/Contents/Info.plist
./Cooee.app/Contents/MacOS/cooee-desktop
";
    assert!(validate_tar_entries(ok_listing).is_ok());
    assert!(validate_tar_entries("").is_err());
    assert!(validate_tar_entries("/Applications/Cooee.app/Contents/Info.plist").is_err());
    assert!(validate_tar_entries("Cooee.app/../../etc/passwd").is_err());
    assert!(validate_tar_entries("Other.app/Contents/Info.plist").is_err());
}

#[test]
fn bundle_path_and_startup_gate_rules() {
    let exe = Path::new("/Applications/Cooee.app/Contents/MacOS/cooee-desktop");
    assert_eq!(
        current_app_bundle_path(exe),
        Some(PathBuf::from("/Applications/Cooee.app"))
    );
    assert_eq!(
        current_app_bundle_path(Path::new("/usr/local/bin/cooee-desktop")),
        None
    );

    let release_build = build_info("0.1.0", Some("abcdef1"), Some("build-abcdef1"), None);
    let dev_build = build_info("0.1.0", None, None, None);
    let bundle = Path::new("/Applications/Cooee.app");

    assert!(should_run_startup_update_check(
        &release_build,
        Some(bundle),
        false
    ));
    assert!(!should_run_startup_update_check(
        &release_build,
        Some(bundle),
        true
    ));
    assert!(!should_run_startup_update_check(
        &release_build,
        None,
        false
    ));
    assert!(!should_run_startup_update_check(
        &dev_build,
        Some(bundle),
        false
    ));
}

#[test]
fn collect_desktop_releases_filters_drafts_prereleases_and_incomplete_assets() {
    let releases = vec![
        GitHubRelease {
            tag_name: "build-staging-1111111".into(),
            target_commitish: "1111111".into(),
            draft: false,
            prerelease: true,
            html_url: String::new(),
            assets: vec![
                GitHubAsset {
                    name: macos_app_asset_name("build-staging-1111111"),
                    browser_download_url: "https://example.test/pre.tar.gz".into(),
                },
                GitHubAsset {
                    name: "SHA256SUMS".into(),
                    browser_download_url: "https://example.test/SHA256SUMS".into(),
                },
            ],
        },
        GitHubRelease {
            tag_name: "v0.2.0".into(),
            target_commitish: "2222222".into(),
            draft: false,
            prerelease: false,
            html_url: "https://example.test/v0.2.0".into(),
            assets: vec![
                GitHubAsset {
                    name: macos_app_asset_name("v0.2.0"),
                    browser_download_url: "https://example.test/v0.2.0.tar.gz".into(),
                },
                GitHubAsset {
                    name: "SHA256SUMS".into(),
                    browser_download_url: "https://example.test/SHA256SUMS".into(),
                },
            ],
        },
    ];
    let collected = collect_desktop_releases(&releases);
    assert_eq!(collected.len(), 1);
    assert_eq!(collected.first().map(|u| u.tag.as_str()), Some("v0.2.0"));
}

#[test]
fn update_state_prevents_concurrent_checks_and_installs() {
    let mut state = UpdateState::Idle;
    assert!(state.begin_check());
    assert!(!state.begin_check());
    assert!(state.begin_install("v0.2.0"));
    assert!(!state.begin_install("v0.2.0"));
    assert!(!state.begin_check());
}

#[tokio::test]
async fn check_for_update_discovers_newer_release_from_mock_github() -> Result<(), String> {
    let app = Router::new()
        .route(
            "/repos/jirathip-dev/cooee/releases",
            get(|| async {
                Json(json!([
                    {
                        "tag_name": "build-2222222",
                        "target_commitish": "2222222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                        "draft": false,
                        "prerelease": false,
                        "html_url": "https://github.com/jirathip-dev/cooee/releases/tag/build-2222222",
                        "assets": [
                            {
                                "name": "Cooee-build-2222222-aarch64.app.tar.gz",
                                "browser_download_url": "http://127.0.0.1/asset.tar.gz"
                            },
                            {
                                "name": "SHA256SUMS",
                                "browser_download_url": "http://127.0.0.1/SHA256SUMS"
                            }
                        ]
                    }
                ]))
            }),
        )
        .route(
            "/repos/jirathip-dev/cooee/compare/{spec}",
            get(|AxumPath(spec): AxumPath<String>| async move {
                let body: Value = if spec.contains("2222222") {
                    json!({ "status": "ahead", "ahead_by": 2, "behind_by": 0 })
                } else {
                    json!({ "status": "behind", "ahead_by": 0, "behind_by": 1 })
                };
                (StatusCode::OK, Json(body))
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| e.to_string())?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let server = tokio::spawn(async move {
        drop(axum::serve(listener, app).await);
    });

    let cfg = UpdaterConfig {
        api_base: format!("http://{addr}"),
        repo: "jirathip-dev/cooee".to_owned(),
        current: build_info(
            "0.1.0",
            Some("1111111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
            Some("build-1111111"),
            None,
        ),
    };
    let outcome = check_for_update(&cfg).await;
    server.abort();

    assert!(matches!(
        outcome,
        Ok(CheckOutcome::Available(ref u)) if u.tag == "build-2222222"
    ));
    Ok(())
}
