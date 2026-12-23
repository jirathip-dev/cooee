//! The routines: the list and each one's edit and delete, Settings › routines as typed data (legacy
//! `screens/routines.rs`: the caps, today's tallies, the paused heartbeats and resuming them), the New routine form
//! from a chat (legacy `screens/routine.rs`), and the agent's own `create_routine` and `stop_routine`.

use axum::{
    Router,
    extract::{Path, State},
    http::HeaderMap,
};
use cooee_core::{
    Thread,
    api::{
        AgentAsk, GuardRow, PausedBeat, PerDay, RoutineDraft, RoutineForm, RoutineGuards, Said,
        paused_text,
    },
    routines::{Ask, Edit, Routine, local},
};
use serde::Deserialize;

use super::on;
use crate::{
    Hub, HubError,
    http::{Answer, AppState, Json, Result, bearer, blocking, now},
    recipe::refused,
    routing::{delete, get, post},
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

fn form(app: &AppState, hub: &Hub, id: &str) -> Result<RoutineForm, HubError> {
    let (meta, _) = hub.thread(id)?;
    let all = hub.personas();
    let own = all.iter().find(|p| p.id == meta.profile).or(all.first());
    let agent = own.map_or_else(String::new, |p| p.name.clone());
    let now = now();
    let today = local(now, app.runner.offset(now));
    let today = today.split(' ').next().unwrap_or_default().to_owned();
    let names = all.iter().map(|p| p.name.clone()).collect();
    Ok(RoutineForm::new(names, agent, today))
}

async fn new_form(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<RoutineForm>> {
    let a = app.clone();
    Ok(Answer(
        blocking(&app.hub, move |hub| form(&a, hub, &id)).await,
    ))
}

fn create(app: &AppState, hub: &Hub, (id, d): (&str, RoutineDraft)) -> Result<Routine, HubError> {
    let (meta, _) = hub.thread(id)?;
    let all = hub.personas();
    let p = all.iter().find(|p| p.name == d.agent);
    let p = p.ok_or_else(|| refused(format!("NO_PERSONA: no persona {}", d.agent)))?;
    let from = Thread {
        id: meta.id,
        agent: p.agent.clone(),
        account: p.account.clone().unwrap_or_default(),
        profile: p.id.clone(),
        model: p.model.clone(),
        effort: p.effort.clone(),
        ..Thread::default()
    };
    let now = now();
    let (when, until) = d.when((now, app.runner.offset(now))).map_err(refused)?;
    let ask = Ask {
        name: d.name,
        when: Some(when),
        github: None,
        webhook: None,
        mail: false,
        prompt: d.prompt,
        script: None,
        place: "new_thread".to_owned(),
        until,
    };
    app.runner.make(id, ask, &from, now).map_err(refused)
}

async fn new_routine(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(d): Json<RoutineDraft>,
) -> Result<Answer<Routine>> {
    let a = app.clone();
    Ok(Answer(
        blocking(&app.hub, move |hub| create(&a, hub, (&id, d))).await,
    ))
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
            post(routine_edit).merge(delete(routine_delete)),
        )
        .route("/routines/{id}/resume", post(resume))
        .route("/heartbeats/{persona}/resume", post(resume_beat))
        .route(
            "/threads/{id}/routine",
            get(new_form).merge(post(new_routine)),
        )
}
