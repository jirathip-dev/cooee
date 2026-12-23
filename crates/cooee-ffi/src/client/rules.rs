//! Per-persona approval rules and permission mode calls on [`CooeeClient`].

use std::path::PathBuf;

use cooee_proto::action::Kind;
use cooee_proto::api::{AsksMode, NewRule, RuleRow};

use super::{CooeeClient, safe_path};
use crate::models::{AsksModeKind, NewRuleInput, RuleItem};
use crate::{FfiError, runtime};

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Read => "read",
        Kind::Edit => "edit",
        Kind::Run => "run",
        Kind::Search => "search",
        Kind::Fetch => "fetch",
        Kind::Tool => "tool",
        Kind::Other => "other",
    }
}

#[uniffi::export]
impl CooeeClient {
    /// `GET /personas/{id}/rules`: the persona's approval rules, strictest first.
    pub async fn rules(&self, persona_id: String) -> Result<Vec<RuleItem>, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/rules")?;
        runtime::run(async move {
            let rows: Vec<RuleRow> = conn.get(&path).await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /personas/{id}/rules`: adds one approval rule.
    pub async fn add_rule(
        &self,
        persona_id: String,
        rule: NewRuleInput,
    ) -> Result<RuleItem, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/rules")?;
        let body = NewRule {
            effect: rule.effect.as_str().to_owned(),
            kind: kind_name(rule.kind).to_owned(),
            pattern: rule.pattern,
            folder: rule.folder.filter(|f| !f.is_empty()).map(PathBuf::from),
        };
        runtime::run(async move {
            let saved: RuleRow = conn.post(&path, &body).await?.ok()?.decode()?;
            Ok(saved.into())
        })
        .await
    }

    /// `DELETE /personas/{id}/rules/{rule_id}`: removes one rule.
    pub async fn remove_rule(&self, persona_id: String, rule_id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let tail = safe_path("/rules", &rule_id, "")?;
        let path = safe_path("/personas", &persona_id, &tail)?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /personas/{id}/asks`: the persona's fallback permission mode.
    pub async fn asks_mode(&self, persona_id: String) -> Result<AsksModeKind, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/asks")?;
        runtime::run(async move {
            let mode: AsksMode = conn.get(&path).await?.ok()?.decode()?;
            Ok(mode.asks.into())
        })
        .await
    }

    /// `PUT /personas/{id}/asks`: updates the persona's fallback permission mode.
    pub async fn set_asks_mode(
        &self,
        persona_id: String,
        mode: AsksModeKind,
    ) -> Result<AsksModeKind, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/asks")?;
        let body = AsksMode { asks: mode.into() };
        runtime::run(async move {
            let saved: AsksMode = conn.put(&path, &body).await?.ok()?.decode()?;
            Ok(saved.asks.into())
        })
        .await
    }
}
