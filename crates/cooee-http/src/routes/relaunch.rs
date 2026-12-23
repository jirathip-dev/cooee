//! Relaunching a thread's agent: in another folder (`POST /threads/{id}/folder`) or as another agent
//! (`POST /threads/{id}/agent`, the persona following it; a failed switch says so in the chat).

use std::path::{Path as FsPath, PathBuf};

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    Body, Item,
    agents::{self, Seat},
    api::{Attach, Switch},
};

use crate::{
    Hub, HubError,
    http::{Answer, AppState, Json, Result, off, threads},
    recipe::{Data, profiles, recipe, seated},
    routing::post,
};

async fn attach(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(a): Json<Attach>,
) -> Result<Answer<Item>> {
    let (hub, logins, data) = (app.hub, app.logins, app.data);
    let done = off(move || {
        let (t, _) = hub.thread(&id)?;
        let (data, config) = (&data.0, data.1.as_deref());
        let list = profiles((data, config));
        let (_, _, recipe) = recipe(
            &logins,
            (data, config, &list, &hub.mcp()?),
            (&t.agent, Some(&t.account), &t.profile),
            PathBuf::new(),
            ((t.model, t.effort), t.setup),
        )?;
        hub.attach(&id, &a.folder, &recipe)
    });
    Ok(Answer(done.await))
}

fn switch_to(
    (hub, logins, data): (&Hub, &cooee_core::logins::Logins, &Data),
    id: &str,
    agent: &str,
) -> Result<Item, HubError> {
    let known = hub.agents().map_err(HubError::Refused)?;
    if !known.iter().any(|a| a.id == agent) {
        return Err(HubError::Refused(format!("no agent {agent}")));
    }
    let seat = Seat {
        agent: agent.to_owned(),
        account: None,
    };
    let (was, _) = hub.thread(id)?;
    let dirs = (data.0.as_path(), data.1.as_deref());
    let switched = seated(hub, logins, dirs, id, &seat).and_then(|r| hub.switch(id, agent, &r));
    match switched {
        Ok(item) => persona_follows(dirs, &was.profile, agent).map(|()| item),
        Err(e) if was.agent == agent => Err(e),
        Err(e) => {
            let text = format!("still on {} · the switch to {agent} failed: {e}", was.agent);
            hub.say(id, Body::Note { text })?;
            Err(e)
        }
    }
}

async fn switch(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(s): Json<Switch>,
) -> Result<Answer<Item>> {
    let (hub, logins, data) = (app.hub, app.logins, app.data);
    let done = off(move || switch_to((&hub, &logins, &data), &id, &s.agent));
    Ok(Answer(done.await))
}

fn persona_follows(
    (data, config): (&FsPath, Option<&FsPath>),
    persona: &str,
    agent: &str,
) -> Result<(), HubError> {
    let Some(config) = config else { return Ok(()) };
    if agents::find(Some(config), data, persona).is_err() {
        return Ok(());
    }
    agents::switched(config, data, persona, agent)
        .map(drop)
        .map_err(|e| HubError::Refused(e.to_string()))
}

pub(super) fn routes() -> Router<AppState> {
    threads(
        Router::new()
            .route("/threads/{id}/folder", post(attach))
            .route("/threads/{id}/agent", post(switch)),
    )
}
