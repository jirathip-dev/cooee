use std::{io, sync::Arc};

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    agents::{self, Agent},
    api::{AgentRow, GapRow, ModelList, NoteText, Said},
    memory::{self, By, Edit, Note},
};

use super::on;
use crate::{
    HubError,
    http::{Answer, AppState, Json, Result, now},
    recipe::refused,
    routing::{delete, get, post, put},
};

async fn agent_list(State(app): State<AppState>) -> Result<Answer<Vec<AgentRow>>> {
    let (hub, logins) = (Arc::clone(&app.hub), Arc::clone(&app.logins));
    let rows = crate::http::off(move || {
        let agents = hub.agents().map_err(refused)?;
        let rows = agents.into_iter().map(|a| AgentRow {
            efforts: logins.efforts(&a.id),
            gaps: logins.gaps(&a.id).into_iter().map(GapRow::from).collect(),
            sign_in: logins.sign_in(&a.id, None),
            provider: logins.provider_of(&a.id),
            name: a.name,
            icon: a.icon,
            id: a.id,
        });
        Ok(rows.collect())
    });
    Ok(Answer(rows.await))
}

async fn model_list(State(app): State<AppState>) -> Json<Vec<ModelList>> {
    let lists = app.hub.models().into_iter().map(|o| ModelList {
        short: o.short_names().into_iter().collect(),
        agent: o.agent,
        account: o.account,
        seen: o.seen,
        models: o.models,
    });
    Json(lists.collect())
}

async fn persona_list(State(app): State<AppState>) -> Result<Answer<Vec<Agent>>> {
    let hub = Arc::clone(&app.hub);
    Ok(Answer(
        on::personas(&app, move |_, _| Ok(hub.personas().to_vec())).await,
    ))
}

async fn persona_new(State(app): State<AppState>, Json(p): Json<Agent>) -> Result<Answer<Agent>> {
    let p = Agent {
        id: String::new(),
        ..p
    };
    Ok(Answer(on::save(&app, p).await))
}

async fn persona_get(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<Agent>> {
    Ok(Answer(
        on::personas(&app, move |d, c| agents::find(Some(c), d, &id)).await,
    ))
}

async fn persona_put(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(p): Json<Agent>,
) -> Result<Answer<Agent>> {
    Ok(Answer(on::save(&app, Agent { id, ..p }).await))
}

async fn removed(app: &AppState, id: String) -> Result<(), HubError> {
    let runner = Arc::clone(&app.runner);
    let remove = move |_: &std::path::Path, c: &std::path::Path| {
        let routines = || runner.delete_of(&id).map_err(io::Error::other);
        agents::remove(&agents::home(c, &id)?, routines)
    };
    on::personas(app, remove).await
}

async fn persona_delete(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<Said>> {
    Ok(Answer(
        removed(&app, id).await.map(|()| Said::new("deleted")),
    ))
}

async fn memory_list(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<Vec<Note>>> {
    let notes = on::personas(&app, move |_, c| Ok(memory::notes(&agents::home(c, &id)?)));
    Ok(Answer(notes.await))
}

fn text(n: NoteText, replaces: Option<String>) -> Edit {
    Edit {
        text: Some(n.text),
        replaces,
        ..Edit::default()
    }
}

fn dropped(name: String) -> Edit {
    Edit {
        forget: vec![name],
        ..Edit::default()
    }
}

async fn persona_edit(app: &AppState, id: String, e: Edit) -> Result<Answer<Option<Note>>> {
    let edit = move |_: &std::path::Path, c: &std::path::Path| {
        memory::remember(&agents::home(c, &id)?, By::Owner, &e, now())
    };
    Ok(Answer(on::personas(app, edit).await))
}

async fn memory_add(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(n): Json<NoteText>,
) -> Result<Answer<Option<Note>>> {
    persona_edit(&app, id, text(n, None)).await
}

async fn memory_put(
    State(app): State<AppState>,
    Path((id, name)): Path<(String, String)>,
    Json(n): Json<NoteText>,
) -> Result<Answer<Option<Note>>> {
    persona_edit(&app, id, text(n, Some(name))).await
}

async fn memory_drop(
    State(app): State<AppState>,
    Path((id, name)): Path<(String, String)>,
) -> Result<Answer<Option<Note>>> {
    persona_edit(&app, id, dropped(name)).await
}

async fn memory_clear(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<Said>> {
    let done = on::personas(&app, move |_, c| memory::forget(&agents::home(c, &id)?)).await;
    Ok(Answer(done.map(|()| Said::new("cleared"))))
}

async fn facts(State(app): State<AppState>) -> Result<Answer<Vec<Note>>> {
    Ok(Answer(on::personas(&app, |_, c| memory::owner(c)).await))
}

async fn fact_edit(app: &AppState, e: Edit) -> Result<Answer<Option<Note>>> {
    let edit =
        move |_: &std::path::Path, c: &std::path::Path| memory::owner_edit(c, By::Owner, &e, now());
    Ok(Answer(on::personas(app, edit).await))
}

async fn fact_add(
    State(app): State<AppState>,
    Json(n): Json<NoteText>,
) -> Result<Answer<Option<Note>>> {
    fact_edit(&app, text(n, None)).await
}

async fn fact_put(
    State(app): State<AppState>,
    Path(name): Path<String>,
    Json(n): Json<NoteText>,
) -> Result<Answer<Option<Note>>> {
    fact_edit(&app, text(n, Some(name))).await
}

async fn fact_drop(
    State(app): State<AppState>,
    Path(name): Path<String>,
) -> Result<Answer<Option<Note>>> {
    fact_edit(&app, dropped(name)).await
}

async fn facts_clear(State(app): State<AppState>) -> Result<Answer<Said>> {
    let done = on::personas(&app, |_, c| memory::forget_owner(c)).await;
    Ok(Answer(done.map(|()| Said::new("cleared"))))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/owner/memory",
            get(facts).merge(post(fact_add)).merge(delete(facts_clear)),
        )
        .route(
            "/owner/memory/{name}",
            put(fact_put).merge(delete(fact_drop)),
        )
        .route("/personas", get(persona_list).merge(post(persona_new)))
        .route("/models", get(model_list))
        .route("/agents", get(agent_list))
        .route(
            "/personas/{id}",
            get(persona_get)
                .merge(put(persona_put))
                .merge(delete(persona_delete)),
        )
        .route(
            "/personas/{id}/memory",
            get(memory_list)
                .merge(post(memory_add))
                .merge(delete(memory_clear)),
        )
        .route(
            "/personas/{id}/memory/{name}",
            put(memory_put).merge(delete(memory_drop)),
        )
}
