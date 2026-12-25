use axum::{
    Router,
    extract::{Path, State},
    http::HeaderMap,
};
use cooee_core::{
    Thread,
    api::{
        AgentAsk, GuardRow, PausedBeat, PerDay, RoutineDraft, RoutineGuards, RoutineKey,
        RoutineSave, RoutineSheet, Said, paused_text,
    },
    routines::{Ask, Edit, Routine, runtime::Runner},
};
use serde::Deserialize;

use super::on;
use crate::{
    Hub, HubError,
    http::{Answer, AppState, Json, Result, bearer, blocking, now},
    recipe::refused,
    routing::{delete, get, post, put},
};

async fn routine_list(State(app): State<AppState>) -> Result<Answer<Vec<Routine>>> {
    Ok(Answer(on::runner(&app, |r| r.list()).await))
}

async fn routine_edit(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(e): Json<Edit>,
) -> Result<Answer<Routine>> {
    Ok(Answer(
        on::runner(&app, move |r| r.edit(&id, e, now())).await,
    ))
}

async fn routine_delete(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<Said>> {
    let done = on::runner(&app, move |r| r.delete(&id)).await;
    Ok(Answer(done.map(|()| Said::new("deleted"))))
}

async fn guards_of(app: &AppState) -> Result<RoutineGuards, HubError> {
    let g = on::runner(app, |r| r.guards(now())).await?;
    let beats = on::runner(app, |r| Ok(r.paused_beats())).await?;
    let beats = beats.iter().map(|(p, why)| PausedBeat {
        persona: p.id.clone(),
        name: p.name.clone(),
        paused: paused_text(why),
    });
    Ok(RoutineGuards {
        per_day: g.per_day.get(),
        rows: g.rows.iter().map(GuardRow::from).collect(),
        beats: beats.collect(),
    })
}

async fn guards(State(app): State<AppState>) -> Result<Answer<RoutineGuards>> {
    Ok(Answer(guards_of(&app).await))
}

async fn set_cap(
    State(app): State<AppState>,
    Json(p): Json<PerDay>,
) -> Result<Answer<RoutineGuards>> {
    if let Err(e) = on::runner(&app, move |r| r.set_default(&p.per_day).map(drop)).await {
        return Ok(Answer(Err(e)));
    }
    Ok(Answer(guards_of(&app).await))
}

async fn resume(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<RoutineGuards>> {
    if let Err(e) = on::runner(&app, move |r| r.keep(&id, true, now()).map(drop)).await {
        return Ok(Answer(Err(e)));
    }
    Ok(Answer(guards_of(&app).await))
}

async fn resume_beat(
    State(app): State<AppState>,
    Path(persona): Path<String>,
) -> Result<Answer<RoutineGuards>> {
    let kept = on::runner(&app, move |r| r.keep_beat(&persona, true, now()).map(drop)).await;
    if let Err(e) = kept {
        return Ok(Answer(Err(e)));
    }
    Ok(Answer(guards_of(&app).await))
}

async fn sheet(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<RoutineSheet>> {
    Ok(Answer(on::runner(&app, move |r| r.sheet(&id, now())).await))
}

async fn save(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(s): Json<RoutineSave>,
) -> Result<Answer<RoutineSheet>> {
    Ok(Answer(
        on::runner(&app, move |r| r.save(&id, s, now())).await,
    ))
}

async fn key(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<RoutineKey>> {
    let key = on::runner(&app, move |r| r.key(&id)).await;
    Ok(Answer(key.map(|key| RoutineKey { key })))
}

async fn new_sheet(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<RoutineSheet>> {
    let runner = app.runner.clone();
    let blank = blocking(&app.hub, move |hub| {
        let (meta, _) = hub.thread(&id)?;
        let all = hub.personas();
        let own = all.iter().find(|p| p.id == meta.profile).or(all.first());
        let own = own.ok_or_else(|| refused("make a bot first"))?;
        Ok(runner.blank(&own.id, now()))
    });
    Ok(Answer(blank.await))
}

fn create(
    runner: &Runner<Hub>,
    hub: &Hub,
    (id, d): (&str, RoutineDraft),
) -> Result<RoutineSheet, HubError> {
    let (meta, _) = hub.thread(id)?;
    let all = hub.personas();
    let p = all.iter().find(|p| p.id == d.agent);
    let p = p.ok_or_else(|| refused(format!("NO_PERSONA: there is no bot {}", d.agent)))?;
    let from = Thread {
        id: meta.id,
        agent: p.agent.clone(),
        account: p.account.clone().unwrap_or_default(),
        profile: p.id.clone(),
        model: p.model.clone(),
        effort: p.effort.clone(),
        ..Thread::default()
    };
    runner.add(d, &from, now()).map_err(refused)
}

async fn new_routine(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(d): Json<RoutineDraft>,
) -> Result<Answer<RoutineSheet>> {
    let runner = app.runner.clone();
    let made = blocking(&app.hub, move |hub| create(&runner, hub, (&id, d)));
    Ok(Answer(made.await))
}

async fn mcp_routine(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    let token = bearer(&headers);
    let made = on::runner(&app, move |r| {
        let ask: Ask = serde_json::from_value(a.server).map_err(|e| e.to_string())?;
        r.create((&a.thread, &token), ask, now())
    });
    Ok(Answer(made.await))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stop {
    id: String,
}

async fn mcp_routine_stop(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(a): Json<AgentAsk>,
) -> Result<Answer<String>> {
    let token = bearer(&headers);
    let stopped = on::runner(&app, move |r| {
        let ask: Stop = serde_json::from_value(a.server).map_err(|e| e.to_string())?;
        r.stop((&a.thread, &token), &ask.id, now())
    });
    Ok(Answer(stopped.await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/mcp/agent/routine", post(mcp_routine))
        .route("/mcp/agent/routine/stop", post(mcp_routine_stop))
        .route("/routines", get(routine_list))
        .route("/routines/guards", get(guards))
        .route("/routines/cap", post(set_cap))
        .route(
            "/routines/{id}",
            get(sheet)
                .merge(put(save))
                .merge(post(routine_edit))
                .merge(delete(routine_delete)),
        )
        .route("/routines/{id}/key", get(key))
        .route("/routines/{id}/resume", post(resume))
        .route("/heartbeats/{persona}/resume", post(resume_beat))
        .route(
            "/threads/{id}/routine",
            get(new_sheet).merge(post(new_routine)),
        )
}
