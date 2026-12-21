//! Zed-style pure-Rust in-app updater targeting GitHub Releases (`jirathip-dev/cooee`).
//!
//! Checks GitHub Releases, compares the running build version/SHA using verified commit ancestry
//! and semver ordering (rejecting downgrades), downloads `Cooee-<tag>-aarch64.app.tar.gz` and
//! `SHA256SUMS`, verifies SHA-256 digests, tar entry paths, and Developer ID code signatures,
//! swaps `Cooee.app` via a crash-recoverable transaction, and relaunches via `/usr/bin/open`.
//! Zero Sparkle or Objective-C dependencies.

#![cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "updater items are consumed by the macOS GPUI ui module"
    )
)]

mod codesign;
mod github;
mod install;
mod swap;
mod swap_fs;
mod swap_paths;
mod swap_recovery;
mod verify;
mod version;

#[cfg(test)]
mod swap_tests;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

#[cfg(any(target_os = "macos", test))]
pub(crate) use github::check_for_update;
#[cfg(test)]
pub(crate) use github::{GitHubAsset, GitHubRelease, collect_desktop_releases};
#[cfg(target_os = "macos")]
pub(crate) use install::install_update;
#[cfg(target_os = "macos")]
pub(crate) use swap_recovery::{acknowledge_startup_if_pending, recover_interrupted_swaps};
#[cfg(test)]
pub(crate) use verify::{parse_sha256sums, sha256_hex, validate_tar_entries};
use version::is_hex_sha;
#[cfg(test)]
pub(crate) use version::{
    CommitRelation, UpdateComparison, compare_release, extract_build_sha, parse_semver, shas_match,
};

/// Default GitHub REST API base URL.
pub(crate) const DEFAULT_GITHUB_API_BASE: &str = "https://api.github.com";

/// Default upstream GitHub repository hosting Cooee desktop releases.
pub(crate) const DEFAULT_GITHUB_REPO: &str = "jirathip-dev/cooee";

/// Expected macOS `.app` bundle directory name inside the release tarball.
pub(crate) const APP_BUNDLE_NAME: &str = "Cooee.app";

/// Expected executable name inside `Cooee.app/Contents/MacOS/`.
pub(crate) const APP_EXECUTABLE_NAME: &str = "cooee-desktop";

/// Expected macOS bundle identifier for signed `Cooee.app` releases.
pub(crate) const EXPECTED_BUNDLE_IDENTIFIER: &str = "com.jirathip.cooee.desktop";

/// Release asset holding SHA-256 checksums for all artifacts.
pub(crate) const SHA256SUMS_ASSET: &str = "SHA256SUMS";

/// Environment variable that disables the silent startup update check.
#[cfg(target_os = "macos")]
pub(crate) const NO_UPDATE_CHECK_ENV: &str = "COOEE_NO_UPDATE_CHECK";

const MIN_SHA_PREFIX: usize = 7;

/// Compile-time identity of the running `cooee-desktop` binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInfo {
    /// Crate semver from `Cargo.toml` (e.g. `"0.1.0"`).
    pub version: String,
    /// Full or short git commit SHA injected via `COOEE_BUILD_SHA` in release builds.
    pub commit_sha: Option<String>,
    /// Release tag injected via `COOEE_BUILD_TAG` in release builds (e.g. `"build-abc1234"` or `"v0.1.0"`).
    pub build_tag: Option<String>,
    /// Commit Unix timestamp injected via `COOEE_BUILD_COMMIT_TIMESTAMP` in release builds.
    pub commit_timestamp: Option<i64>,
}

impl BuildInfo {
    /// Reads build identity from compile-time Cargo and release environment variables.
    #[must_use]
    pub fn current() -> Self {
        let commit_sha = option_env!("COOEE_BUILD_SHA")
            .map(str::trim)
            .filter(|s| is_hex_sha(s))
            .map(str::to_ascii_lowercase);
        let build_tag = option_env!("COOEE_BUILD_TAG")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let commit_timestamp = option_env!("COOEE_BUILD_COMMIT_TIMESTAMP")
            .map(str::trim)
            .and_then(|s| s.parse::<i64>().ok());
        Self {
            version: env!("CARGO_PKG_VERSION").to_owned(),
            commit_sha,
            build_tag,
            commit_timestamp,
        }
    }

    /// Short human-readable build stamp (e.g. `"0.1.0 (abc1234)"` or `"0.1.0 (dev)"`).
    #[must_use]
    pub fn display_version(&self) -> String {
        let stamp = self
            .commit_sha
            .as_deref()
            .map_or("dev", |sha| sha.get(..MIN_SHA_PREFIX).unwrap_or(sha));
        format!("{} ({stamp})", self.version)
    }

    /// Single-line version string printed by `cooee-desktop --version`.
    #[must_use]
    pub fn cli_version(&self) -> String {
        format!("{APP_EXECUTABLE_NAME} {}", self.display_version())
    }
}

/// Metadata for a downloadable macOS desktop release from GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableUpdate {
    pub tag: String,
    pub target_commitish: Option<String>,
    pub asset_name: String,
    pub asset_url: String,
    pub sums_url: String,
    pub html_url: String,
}

/// Progress sub-step while downloading and installing an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallStage {
    Downloading,
    Verifying,
    Extracting,
    Swapping,
    Relaunching,
}

impl InstallStage {
    /// Concise status label for sidebar / settings UI.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Downloading => "Downloading…",
            Self::Verifying => "Verifying SHA-256…",
            Self::Extracting => "Extracting…",
            Self::Swapping => "Installing…",
            Self::Relaunching => "Relaunching…",
        }
    }
}

/// Reactive UI state for the in-app updater.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate {
        latest_tag: Option<String>,
    },
    Available(AvailableUpdate),
    Installing {
        tag: String,
        stage: InstallStage,
    },
    Restarting {
        tag: String,
    },
    Error(String),
}

impl UpdateState {
    /// Synchronously enters [`Self::Checking`] unless a check or install is already running.
    pub fn begin_check(&mut self) -> bool {
        if matches!(
            self,
            Self::Checking | Self::Installing { .. } | Self::Restarting { .. }
        ) {
            return false;
        }
        *self = Self::Checking;
        true
    }

    /// Synchronously enters [`Self::Installing`] to prevent double-click races.
    pub fn begin_install(&mut self, tag: &str) -> bool {
        if matches!(self, Self::Installing { .. } | Self::Restarting { .. }) {
            return false;
        }
        *self = Self::Installing {
            tag: tag.to_owned(),
            stage: InstallStage::Downloading,
        };
        true
    }
}

/// Configuration for an update check against GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdaterConfig {
    pub api_base: String,
    pub repo: String,
    pub current: BuildInfo,
}

impl Default for UpdaterConfig {
    fn default() -> Self {
        Self {
            api_base: DEFAULT_GITHUB_API_BASE.to_owned(),
            repo: DEFAULT_GITHUB_REPO.to_owned(),
            current: BuildInfo::current(),
        }
    }
}

/// Outcome returned by [`check_for_update`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    UpToDate { latest_tag: Option<String> },
    Available(AvailableUpdate),
}

/// Expected tarball asset name for a given release tag.
#[must_use]
pub fn macos_app_asset_name(tag: &str) -> String {
    format!("Cooee-{tag}-aarch64.app.tar.gz")
}

/// Resolves the enclosing `*.app` bundle path when `exe_path` is `.../Cooee.app/Contents/MacOS/<bin>`.
#[must_use]
pub fn current_app_bundle_path(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name()? != "MacOS" {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name()? != "Contents" {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    let is_app = app_dir
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
    is_app.then(|| app_dir.to_path_buf())
}

/// Resolves the enclosing `.app` bundle path for the currently running executable, if any.
#[must_use]
pub fn running_app_bundle_path() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.canonicalize().ok().or(Some(exe)))
        .and_then(|exe| current_app_bundle_path(&exe))
}

/// Returns `true` when the silent startup update check should run:
/// not disabled via `COOEE_NO_UPDATE_CHECK`, built with a release commit SHA,
/// and running from inside a macOS `.app` bundle.
#[must_use]
pub fn should_run_startup_update_check(
    current: &BuildInfo,
    app_bundle: Option<&Path>,
    disabled_by_env: bool,
) -> bool {
    !disabled_by_env && current.commit_sha.is_some() && app_bundle.is_some()
}
