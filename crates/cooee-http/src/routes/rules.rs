//! A persona's rules (`/personas/{id}/rules`, `/personas/{id}/rules/{name}`) and when it asks first
//! (`/personas/{id}/asks`).

use std::{
    io,
    path::{Path as FsPath, PathBuf},
};

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    agents,
    api::{AsksMode, Empty, NewRule, RuleRow},
    rules::{Rule, Rules},
};

use super::settings_io::on_personas;
use crate::{
    http::{Answer, AppState, Json, Paired, Result, now},
    routing::{delete, get, post, put},
};

fn home(data: &FsPath, config: &FsPath, id: &str) -> io::Result<(agents::Home, Option<PathBuf>)> {
    let folder = agents::find(Some(config), data, id)?.work_folder();
    Ok((agents::home(config, id)?, folder))
}

fn mode(data: &FsPath, config: &FsPath, id: &str) -> io::Result<AsksMode> {
    let persona = agents::find(Some(config), data, id)?;
    let rules = Rules::load(&agents::home(config, id)?, persona.work_folder().as_deref());
    Ok(AsksMode {
        asks: rules.asks(persona.policy.as_deref()),
    })
}

async fn asks_get(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<AsksMode>> {
    on_personas(&app, move |d, c| mode(d, c, &id)).await
}

async fn asks_set(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(m): Json<AsksMode>,
) -> Result<Answer<AsksMode>> {
    on_personas(&app, move |d, c| {
        let (home, folder) = home(d, c, &id)?;
        Rules::set_asks(&home, folder.as_deref(), m.asks)?;
        mode(d, c, &id)
    })
    .await
}

async fn rule_list(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<Vec<RuleRow>>> {
    on_personas(&app, move |d, c| {
        let (home, folder) = home(d, c, &id)?;
        let rules = Rules::load(&home, folder.as_deref());
        Ok(rules.list().iter().cloned().map(RuleRow::from).collect())
    })
    .await
}

async fn rule_add(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(r): Json<NewRule>,
) -> Result<Answer<RuleRow>> {
    on_personas(&app, move |d, c| {
        let (home, folder) = home(d, c, &id)?;
        let rule = Rule::parse(&r.effect, &r.kind, &r.pattern, r.folder.as_deref())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let rule = Rule {
            by: "settings".to_owned(),
            at: now(),
            ..rule
        };
        Rules::add(&home, folder.as_deref(), rule).map(RuleRow::from)
    })
    .await
}

async fn rule_remove(
    State(app): State<AppState>,
    _: Paired,
    Path((id, rule)): Path<(String, String)>,
) -> Result<Answer<Empty>> {
    on_personas(&app, move |d, c| {
        let (home, folder) = home(d, c, &id)?;
        Rules::remove(&home, folder.as_deref(), &rule).map(|()| Empty {})
    })
    .await
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/personas/{id}/rules", get(rule_list).merge(post(rule_add)))
        .route("/personas/{id}/rules/{name}", delete(rule_remove))
        .route("/personas/{id}/asks", get(asks_get).merge(put(asks_set)))
}
