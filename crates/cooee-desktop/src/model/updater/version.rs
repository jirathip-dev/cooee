//! `SemVer`, git SHA, and commit-ancestry comparison rules for the in-app updater.
//!
//! Ensures older or diverged releases never trigger an accidental downgrade.

use std::cmp::Ordering;

use super::BuildInfo;

const MIN_SHA_PREFIX: usize = 7;

/// Parsed semantic version (`major.minor.patch` with optional pre-release suffix).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Parses a `vX.Y.Z` or `X.Y.Z` tag (optionally with `-prerelease` and `+build` metadata).
#[must_use]
pub(crate) fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let without_build = without_v.split_once('+').map_or(without_v, |(a, _)| a);
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) if !p.is_empty() => (c, Some(p.to_owned())),
        Some(_) => return None,
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

/// Returns `true` if `s` is a valid git hex SHA prefix of at least 7 characters (up to 40).
#[must_use]
pub(crate) fn is_hex_sha(s: &str) -> bool {
    (MIN_SHA_PREFIX..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Extracts `<sha>` from a `build-<sha>` release tag (ignoring branch prerelease tags).
#[must_use]
pub(crate) fn extract_build_sha(tag: &str) -> Option<&str> {
    tag.strip_prefix("build-").filter(|s| is_hex_sha(s))
}

/// Returns `true` when two git commit SHAs share the same lowercase prefix (at least 7 hex chars).
#[must_use]
pub(crate) fn shas_match(a: &str, b: &str) -> bool {
    let a = a.trim();
    let b = b.trim();
    if !is_hex_sha(a) || !is_hex_sha(b) {
        return false;
    }
    let prefix_len = a.len().min(b.len());
    match (a.get(..prefix_len), b.get(..prefix_len)) {
        (Some(pa), Some(pb)) => pa.eq_ignore_ascii_case(pb),
        _ => false,
    }
}

/// Git commit ancestry relation from comparing `current` (base) to `candidate` (head).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitRelation {
    /// Candidate is strictly ahead of current (`ahead_by > 0`, `behind_by == 0`).
    Ahead,
    /// Candidate is the exact same commit (`identical`).
    Identical,
    /// Candidate is strictly behind current (`behind`).
    Behind,
    /// Current and candidate diverged on separate histories (`diverged`).
    Diverged,
}

/// Result of comparing the running build against a candidate GitHub Release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateComparison {
    UpToDate,
    UpdateAvailable,
}

/// Returns `true` if `release_tag` or `release_commitish` matches the exact running build.
#[must_use]
pub(crate) fn is_exact_build_match(
    current: &BuildInfo,
    release_tag: &str,
    release_commitish: Option<&str>,
) -> bool {
    let tag = release_tag.trim();
    if current.build_tag.as_deref() == Some(tag) {
        return true;
    }
    let release_sha = extract_build_sha(tag)
        .or_else(|| release_commitish.map(str::trim).filter(|s| is_hex_sha(s)));
    matches!(
        (current.commit_sha.as_deref(), release_sha),
        (Some(cur), Some(rel)) if shas_match(cur, rel)
    )
}

/// Compares the running [`BuildInfo`] against a candidate GitHub Release, rejecting downgrades.
#[must_use]
pub(crate) fn compare_release(
    current: &BuildInfo,
    release_tag: &str,
    release_commitish: Option<&str>,
    relation: Option<CommitRelation>,
    candidate_commit_timestamp: Option<i64>,
) -> UpdateComparison {
    let tag = release_tag.trim();
    if is_exact_build_match(current, tag, release_commitish) {
        return UpdateComparison::UpToDate;
    }

    if let Some(rel) = relation {
        return match rel {
            CommitRelation::Ahead => UpdateComparison::UpdateAvailable,
            CommitRelation::Identical | CommitRelation::Behind => UpdateComparison::UpToDate,
            CommitRelation::Diverged => {
                compare_semver_only(current, tag).unwrap_or(UpdateComparison::UpToDate)
            }
        };
    }

    if let Some(ver_cmp) = compare_semver_only(current, tag) {
        return ver_cmp;
    }

    if let (Some(cur_ts), Some(cand_ts)) = (current.commit_timestamp, candidate_commit_timestamp) {
        return if cand_ts > cur_ts {
            UpdateComparison::UpdateAvailable
        } else {
            UpdateComparison::UpToDate
        };
    }

    // Local dev builds (no embedded commit SHA or build tag) can still discover published releases.
    if current.commit_sha.is_none() && current.build_tag.is_none() && !tag.is_empty() {
        return UpdateComparison::UpdateAvailable;
    }

    UpdateComparison::UpToDate
}

fn compare_semver_only(current: &BuildInfo, release_tag: &str) -> Option<UpdateComparison> {
    let rel_ver = parse_semver(release_tag)?;
    let cur_ver = current
        .build_tag
        .as_deref()
        .and_then(parse_semver)
        .or_else(|| parse_semver(&current.version))?;
    Some(match rel_ver.cmp(&cur_ver) {
        Ordering::Greater => UpdateComparison::UpdateAvailable,
        Ordering::Less | Ordering::Equal => UpdateComparison::UpToDate,
    })
}
