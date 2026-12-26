use std::{
    io,
    path::{Path as FsPath, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    agents::{self, Agent, Home},
    api::{AsksMode, Empty, NewRule, RuleRow},
    rules::{Rule, Rules},
};

use super::settings_io::on_personas;
use crate::{
    Hub,
    http::{Answer, AppState, Json, Paired, Result, now},
    routing::{delete, get, post, put},
};

struct Kept {
    persona: Agent,
    home: Home,
    folder: Option<PathBuf>,
}

impl Kept {
    fn of(hub: &Hub, (data, config): (&FsPath, &FsPath), id: &str) -> io::Result<Self> {
        let persona = agents::find(Some(config), data, id)?;
        Ok(Self {
            home: agents::home(config, id)?,
            folder: hub.rules_folder(&persona),
            persona,
        })
    }

    fn rules(&self) -> Rules {
        Rules::load(&self.home, self.folder.as_deref())
    }

    fn mode(&self) -> AsksMode {
        AsksMode {
            asks: self.rules().asks(self.persona.policy.as_deref()),
        }
    }
}

async fn on_rules<T: Send + 'static>(
    app: &AppState,
    id: String,
    f: impl FnOnce(&Kept) -> io::Result<T> + Send + 'static,
) -> Result<Answer<T>> {
    let hub = Arc::clone(&app.hub);
    on_personas(app, move |d, c| f(&Kept::of(&hub, (d, c), &id)?)).await
}

async fn asks_get(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<AsksMode>> {
    on_rules(&app, id, |kept| Ok(kept.mode())).await
}

async fn asks_set(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(m): Json<AsksMode>,
) -> Result<Answer<AsksMode>> {
    on_rules(&app, id, move |kept| {
        Rules::set_asks(&kept.home, kept.folder.as_deref(), m.asks)?;
        Ok(kept.mode())
    })
    .await
}

async fn rule_list(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<Vec<RuleRow>>> {
    on_rules(&app, id, move |kept| {
        Ok(kept
            .rules()
            .list()
            .iter()
            .cloned()
            .map(RuleRow::from)
            .collect())
    })
    .await
}

async fn rule_add(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(r): Json<NewRule>,
) -> Result<Answer<RuleRow>> {
    on_rules(&app, id, move |kept| {
        let rule = Rule::parse(&r.effect, &r.kind, &r.pattern, r.folder.as_deref())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let rule = Rule {
            by: "settings".to_owned(),
            at: now(),
            ..rule
        };
        Rules::add(&kept.home, kept.folder.as_deref(), rule).map(RuleRow::from)
    })
    .await
}

async fn rule_remove(
    State(app): State<AppState>,
    _: Paired,
    Path((id, rule)): Path<(String, String)>,
) -> Result<Answer<Empty>> {
    on_rules(&app, id, move |kept| {
        Rules::remove(&kept.home, kept.folder.as_deref(), &rule).map(|()| Empty {})
    })
    .await
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/personas/{id}/rules", get(rule_list).merge(post(rule_add)))
        .route("/personas/{id}/rules/{name}", delete(rule_remove))
        .route("/personas/{id}/asks", get(asks_get).merge(put(asks_set)))
}

#[cfg(test)]
mod tests;
