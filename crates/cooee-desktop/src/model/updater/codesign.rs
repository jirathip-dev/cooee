//! Fail-closed macOS Developer ID code-signature verification for staged `Cooee.app` updates.

use std::path::Path;
use std::process::Command;

use super::{APP_BUNDLE_NAME, EXPECTED_BUNDLE_IDENTIFIER};

const TEAM_ID_LEN: usize = 10;

/// Parsed macOS `codesign -dvv` signature metadata.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct CodeSignInfo {
    pub identifier: Option<String>,
    pub team_id: Option<String>,
    pub authorities: Vec<String>,
    pub adhoc: bool,
}

/// Parses `codesign -dvv` stderr output into [`CodeSignInfo`].
#[must_use]
pub(crate) fn parse_codesign_info(codesign_output: &str) -> CodeSignInfo {
    let mut info = CodeSignInfo::default();
    for raw in codesign_output.lines() {
        let line = raw.trim();
        if let Some(val) = line.strip_prefix("Identifier=") {
            let v = val.trim();
            if !v.is_empty() {
                info.identifier = Some(v.to_owned());
            }
        } else if let Some(val) = line.strip_prefix("TeamIdentifier=") {
            let v = val.trim();
            if !v.is_empty() && !v.eq_ignore_ascii_case("not set") {
                info.team_id = Some(v.to_owned());
            }
        } else if let Some(val) = line.strip_prefix("Authority=") {
            let v = val.trim();
            if !v.is_empty() {
                info.authorities.push(v.to_owned());
            }
        } else if let Some(val) = line.strip_prefix("Signature=")
            && val.trim().eq_ignore_ascii_case("adhoc")
        {
            info.adhoc = true;
        }
    }
    info
}

/// Returns `true` when `team_id` is a valid 10-character Apple Team Identifier.
#[must_use]
pub(crate) fn is_valid_team_id(team_id: &str) -> bool {
    team_id.len() == TEAM_ID_LEN && team_id.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn is_valid_bundle_id(bundle_id: &str) -> bool {
    !bundle_id.is_empty()
        && bundle_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn is_developer_id_authority(authorities: &[String]) -> bool {
    authorities
        .first()
        .is_some_and(|leaf| leaf.starts_with("Developer ID Application:"))
}

/// Builds a macOS `codesign --verify -R` designated requirement validating Apple anchor,
/// Developer ID Application certificate OIDs, exact bundle identifier, and exact Team ID.
pub(crate) fn developer_id_requirement(bundle_id: &str, team_id: &str) -> Result<String, String> {
    if !is_valid_bundle_id(bundle_id) {
        return Err(format!("invalid expected bundle identifier: {bundle_id}"));
    }
    if !is_valid_team_id(team_id) {
        return Err(format!("invalid Apple TeamIdentifier: {team_id}"));
    }
    Ok(format!(
        r#"=identifier "{bundle_id}" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] /* exists */ and certificate leaf[field.1.2.840.113635.100.6.1.13] /* exists */ and certificate leaf[subject.OU] = "{team_id}""#
    ))
}

fn validate_developer_id_info(
    info: &CodeSignInfo,
    label: &str,
    expected_bundle_id: &str,
) -> Result<String, String> {
    if info.adhoc {
        return Err(format!(
            "{label} uses an ad-hoc signature instead of Developer ID Application"
        ));
    }
    let identifier = info
        .identifier
        .as_deref()
        .ok_or_else(|| format!("{label} is missing a signed bundle Identifier"))?;
    if identifier != expected_bundle_id {
        return Err(format!(
            "{label} bundle Identifier mismatch (expected {expected_bundle_id}, got {identifier})"
        ));
    }
    if !is_developer_id_authority(&info.authorities) {
        return Err(format!(
            "{label} is not signed with a Developer ID Application identity"
        ));
    }
    let team_id = info
        .team_id
        .as_deref()
        .ok_or_else(|| format!("{label} is missing a Developer ID TeamIdentifier"))?;
    if !is_valid_team_id(team_id) {
        return Err(format!("{label} has invalid TeamIdentifier: {team_id}"));
    }
    Ok(team_id.to_owned())
}

/// Verifies `live_app` and `staged_app` signatures using injected `codesign` inspection and
/// verification hooks. Always fails closed on any error or missing Developer ID / bundle ID.
pub(crate) fn verify_staged_code_signature_with<Inspect, Verify>(
    live_app: &Path,
    staged_app: &Path,
    expected_bundle_id: &str,
    pinned_team_id: Option<&str>,
    inspect_fn: Inspect,
    verify_fn: Verify,
) -> Result<(), String>
where
    Inspect: Fn(&Path) -> Result<CodeSignInfo, String>,
    Verify: Fn(&Path, &str) -> Result<(), String>,
{
    let live_info = inspect_fn(live_app)
        .map_err(|e| format!("inspecting running {APP_BUNDLE_NAME} signature failed: {e}"))?;
    let expected_team = validate_developer_id_info(
        &live_info,
        &format!("running {APP_BUNDLE_NAME}"),
        expected_bundle_id,
    )?;
    if let Some(pinned) = pinned_team_id
        && expected_team != pinned
    {
        return Err(format!(
            "running {APP_BUNDLE_NAME} TeamIdentifier {expected_team} does not match pinned {pinned}"
        ));
    }

    let requirement = developer_id_requirement(expected_bundle_id, &expected_team)?;
    verify_fn(live_app, &requirement)
        .map_err(|e| format!("running {APP_BUNDLE_NAME} failed Developer ID verification: {e}"))?;

    let staged_info = inspect_fn(staged_app)
        .map_err(|e| format!("inspecting staged {APP_BUNDLE_NAME} signature failed: {e}"))?;
    let staged_team = validate_developer_id_info(
        &staged_info,
        &format!("staged {APP_BUNDLE_NAME}"),
        expected_bundle_id,
    )?;
    if staged_team != expected_team {
        return Err(format!(
            "staged {APP_BUNDLE_NAME} TeamIdentifier mismatch (expected {expected_team}, got {staged_team})"
        ));
    }
    verify_fn(staged_app, &requirement)
        .map_err(|e| format!("staged {APP_BUNDLE_NAME} failed Developer ID verification: {e}"))?;
    Ok(())
}

/// Verifies both the running and staged `Cooee.app` bundles via macOS `/usr/bin/codesign`.
pub(crate) fn verify_staged_code_signature(
    live_app: &Path,
    staged_app: &Path,
) -> Result<(), String> {
    verify_staged_code_signature_with(
        live_app,
        staged_app,
        EXPECTED_BUNDLE_IDENTIFIER,
        None,
        inspect_codesign_bundle,
        verify_codesign_bundle,
    )
}

fn inspect_codesign_bundle(app: &Path) -> Result<CodeSignInfo, String> {
    let out = Command::new("/usr/bin/codesign")
        .arg("-dvv")
        .arg(app)
        .output()
        .map_err(|e| format!("spawning codesign -dvv: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("codesign -dvv failed: {}", stderr.trim()));
    }
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(parse_codesign_info(&combined))
}

fn verify_codesign_bundle(app: &Path, requirement: &str) -> Result<(), String> {
    let out = Command::new("/usr/bin/codesign")
        .args(["--verify", "--deep", "--strict", "-R", requirement])
        .arg(app)
        .output()
        .map_err(|e| format!("spawning codesign --verify: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("codesign --verify failed: {}", stderr.trim()));
    }
    Ok(())
}
