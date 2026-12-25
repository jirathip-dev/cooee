use std::sync::Arc;

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    Item, Turn,
    api::{Archive, ModelPick, Mute, Reaction, ReadMark, SessionSet, SessionSetReply, Title},
};

use crate::{
    Hub, HubError,
    http::{Answer, AppState, Json, Result, blocking},
    routing::post,
};

async fn retitle(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(t): Json<Title>,
) -> Result<Answer<()>> {
    Ok(Answer(
        blocking(&app.hub, move |hub| hub.retitle(&id, &t.title)).await,
    ))
}

async fn archive(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(a): Json<Archive>,
) -> Result<Answer<()>> {
    Ok(Answer(
        blocking(&app.hub, move |hub| hub.archive(&id, a.on)).await,
    ))
}

async fn mute(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(m): Json<Mute>,
) -> Result<Answer<()>> {
    Ok(Answer(
        blocking(&app.hub, move |hub| hub.mute(&id, m.until)).await,
    ))
}

async fn read(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(r): Json<ReadMark>,
) -> Result<Answer<()>> {
    Ok(Answer(
        blocking(&app.hub, move |hub| hub.read(&id, r.item)).await,
    ))
}

async fn unread(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<()>> {
    Ok(Answer(blocking(&app.hub, move |hub| hub.unread(&id)).await))
}

async fn react(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(r): Json<Reaction>,
) -> Result<Answer<Item>> {
    let done = blocking(&app.hub, move |hub| {
        hub.react(&id, r.item, (Item::OWNER, &r.emoji), r.on)
    });
    Ok(Answer(done.await))
}

async fn model(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<ModelPick>,
) -> Result<Answer<Item>> {
    let logins = Arc::clone(&app.logins);
    let done = blocking(&app.hub, move |hub| {
        let agent = hub.thread(&id)?.0.agent;
        if let Some(effort) = &p.effort {
            logins.effort(&agent, effort)?;
        }
        hub.pick(&id, &p.model, p.effort.as_deref())
    });
    Ok(Answer(done.await))
}

fn refused(what: &str, v: &str) -> HubError {
    HubError::Refused(format!("unknown {what} {v:?}"))
}

fn set_session(hub: &Hub, id: &str, s: &SessionSet) -> Result<SessionSetReply, HubError> {
    let effort = s.effort.as_deref();
    let effort = effort
        .map(|v| Turn::parse_effort(v).ok_or_else(|| refused("effort", v)))
        .transpose()?;
    let mode = s.mode.as_deref().or(s.policy.as_deref());
    let policy = mode
        .map(|v| Turn::parse_mode(v).ok_or_else(|| refused("mode", v)))
        .transpose()?;
    let applied = hub.set(id, effort, policy, s.confirm)?;
    let (meta, _) = hub.thread(id)?;
    let slice = hub.slice(id, None, 0, 0)?;
    let now = slice.turn.effort.as_deref().unwrap_or(meta.effort.as_str());
    Ok(SessionSetReply {
        applied,
        effort: Turn::effort_word(now).to_owned(),
        mode: Turn::mode_word(slice.turn.policy).to_owned(),
    })
}

async fn set(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(s): Json<SessionSet>,
) -> Result<Answer<SessionSetReply>> {
    Ok(Answer(
        blocking(&app.hub, move |hub| set_session(hub, &id, &s)).await,
    ))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/threads/{id}/title", post(retitle))
        .route("/threads/{id}/archive", post(archive))
        .route("/threads/{id}/mute", post(mute))
        .route("/threads/{id}/read", post(read))
        .route("/threads/{id}/unread", post(unread))
        .route("/threads/{id}/react", post(react))
        .route("/threads/{id}/model", post(model))
        .route("/threads/{id}/set", post(set))
}
