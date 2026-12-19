//! The persona panel as typed data (legacy `screens/persona.rs`): `GET /personas/{id}/panel` (its routines and
//! heartbeat, memory, skills and the library's), and its actions: teach it from a chat, add a library skill, pick
//! its connectors, test a webhook routine; `GET /personas/{id}/chat` lists the teach actions a chat offers.

use std::path::{Path as Dir, PathBuf};

use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post, put},
};
use cooee_core::{
    Kind, Queued,
    agents::{self, Agent},
    api::{PersonaPanel, RoutineRow, Said, SkillName, SkillRow, Teach, TeachAsk},
    mcp::Pick,
    memory,
    routines::{Mark, Place, Routine},
    skills,
};

use super::on;
use crate::{
    HubError,
    http::{Answer, AppState, Json, Result, blocking, now},
    recipe::refused,
};

const TEACH: [(&str, &str, &str); 2] = [
    (
        "skill",
        "Save as skill",
        "Draft a skill from the steps of this thread and propose it with your skill tool, so I can approve it. \
         Say what you left out.",
    ),
    (
        "routine",
        "Make this a routine",
        "Propose a routine that repeats what this thread did, with create_routine. Say what you left out.",
    ),
];

fn teach_rows() -> Vec<Teach> {
    let rows = TEACH.iter().map(|&(action, label, _)| Teach {
        label: label.to_owned(),
        action: action.to_owned(),
    });
    rows.collect()
}

fn folders(app: &AppState) -> (PathBuf, Option<PathBuf>) {
    (app.data.0.clone(), app.data.1.clone())
}

fn skills_of(home: &agents::Home) -> Vec<SkillRow> {
    let all = skills::folder(home)
        .list()
        .map_or_else(|_| Vec::new(), |l| l.skills);
    let rows = all.into_iter().map(|s| SkillRow {
        name: s.name.into(),
        description: s.description,
    });
    rows.collect()
}

fn library_rows(index: Option<&Dir>, mine: &[SkillRow]) -> Vec<SkillRow> {
    let starter = skills::starter();
    let Ok(lib) = skills::library(index) else {
        return Vec::new();
    };
    let names = lib.sources().iter().flat_map(|s| s.skills.iter());
    names
        .filter(|n| !mine.iter().any(|m| m.name == n.as_ref()))
        .map(|n| {
            let about = starter.iter().find(|s| s.name() == n);
            SkillRow {
                name: n.to_string(),
                description: about.map_or_else(String::new, |s| s.description().to_owned()),
            }
        })
        .collect()
}

fn row(r: &Routine, (url, next, when): (Option<String>, Option<String>, String)) -> RoutineRow {
    RoutineRow {
        id: r.id.clone(),
        name: r.name.clone(),
        when,
        on: r.paused.is_none(),
        url,
        next,
    }
}

/// The panel of persona `id`.
pub(super) async fn panel(app: &AppState, id: String) -> Result<PersonaPanel, HubError> {
    let all = on::runner(app, |r| {
        let t = now();
        let rows = r.list()?.into_iter().map(|x| {
            let shown = (r.url(&x), r.heard(&x, t), r.when(&x, t));
            (row(&x, shown), x.place)
        });
        Ok(rows.collect::<Vec<_>>())
    })
    .await?;
    let who = id.clone();
    let beat = on::runner(app, move |r| Ok(r.beat(&who, now()))).await?;
    let index = app.config.skill_index.clone();
    let (data, config) = folders(app);
    blocking(&app.hub, move |hub| {
        let persona = agents::find(config.as_deref(), &data, &id).map_err(refused)?;
        let chats: Vec<String> = hub
            .list()
            .into_iter()
            .filter(|t| t.persona == persona.id)
            .map(|t| t.id)
            .collect();
        let mine = |(_, place): &&(RoutineRow, Place)| match place {
            Place::Chat { thread } => chats.contains(thread),
            Place::NewThread { who } => who.profile == persona.id,
        };
        let mut routines: Vec<RoutineRow> =
            all.iter().filter(mine).map(|(r, _)| r.clone()).collect();
        routines.extend(beat);
        let home = config
            .as_deref()
            .and_then(|c| agents::home(c, &persona.id).ok());
        let notes = home.as_ref().map_or_else(Vec::new, memory::notes);
        let skills = home.as_ref().map_or_else(Vec::new, skills_of);
        let library = library_rows(index.as_deref(), &skills);
        let teach = teach_rows();
        Ok(PersonaPanel {
            persona,
            routines,
            notes,
            skills,
            library,
            teach,
        })
    })
    .await
}

async fn get_panel(
    State(app): State<AppState>,
    Path(id): Path<String>,
) -> Result<Answer<PersonaPanel>> {
    Ok(Answer(panel(&app, id).await))
}

async fn chat_open(Path(_): Path<String>) -> Json<Vec<Teach>> {
    Json(teach_rows())
}

fn full(p: &Agent, config: Option<&Dir>) -> bool {
    let home = config.and_then(|c| agents::home(c, &p.id).ok());
    home.is_some_and(|h| {
        skills::folder(&h)
            .list()
            .is_ok_and(|l| l.skills.len() + l.refused.len() >= skills::MAX)
    })
}

async fn teach(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(t): Json<TeachAsk>,
) -> Result<Answer<Vec<Queued>>> {
    let Some(&(act, name, text)) = TEACH.iter().find(|(a, ..)| *a == t.action) else {
        return Ok(Answer(Err(refused(format!("no action {}", t.action)))));
    };
    let (data, config) = folders(&app);
    let queued = blocking(&app.hub, move |hub| {
        let (meta, _) = hub.thread(&t.thread)?;
        if meta.kind == Kind::Room || !meta.room.is_empty() {
            return Err(refused("a room has no one persona to ask"));
        }
        let all = agents::list(config.as_deref(), &data);
        let p = all.into_iter().find(|p| p.id == meta.profile);
        let p = p.ok_or_else(|| refused("the thread has no persona"))?;
        if p.id != id {
            return Err(refused(format!("the thread is {}'s", p.name)));
        }
        if act == "skill" && full(&p, config.as_deref()) {
            return Err(refused(format!(
                "{} keeps {} skills already",
                p.name,
                skills::MAX
            )));
        }
        let key = format!("{act}-{}", hub.slice(&t.thread, None, 0, 0)?.skipped_before);
        let mark = Mark {
            id: act.to_owned(),
            name: name.to_owned(),
        };
        hub.queue_as(&t.thread, (text, &key), &[], (Some(mark), None))
    });
    Ok(Answer(queued.await))
}

async fn add_skill(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(s): Json<SkillName>,
) -> Result<Answer<PersonaPanel>> {
    let (data, config) = folders(&app);
    let index = app.config.skill_index.clone();
    let who = id.clone();
    let added = blocking(&app.hub, move |_| {
        let config = config.ok_or_else(|| refused("no config folder"))?;
        let lib = skills::library(index.as_deref()).map_err(refused)?;
        let home = agents::home(&config, &who).map_err(refused)?;
        let name: skills::Name = s.name.parse().map_err(refused)?;
        let work = data.join("skills-fetch");
        lib.add(&skills::folder(&home), &name, &skills::fetch(&work))
            .map_err(refused)
    });
    if let Err(e) = added.await {
        return Ok(Answer(Err(e)));
    }
    Ok(Answer(panel(&app, id).await))
}

/// Puts persona `id` on connector picks `picks`: a newly picked one must be a registry server.
async fn pick(
    State(app): State<AppState>,
    Path(id): Path<String>,
    Json(picks): Json<Vec<Pick>>,
) -> Result<Answer<Agent>> {
    let (data, config) = folders(&app);
    let picked = blocking(&app.hub, move |hub| {
        let servers = hub.mcp()?;
        let had =
            agents::find(config.as_deref(), &data, &id).map_or_else(|_| Vec::new(), |a| a.mcp);
        let unknown = picks
            .iter()
            .filter(|p| !had.contains(p))
            .find(|p| !servers.iter().any(|s| s.name == p.server));
        if let Some(p) = unknown {
            return Err(refused(format!("there is no connector {}", p.server)));
        }
        let config = config.ok_or_else(|| refused("no config folder"))?;
        agents::pick(&config, &data, &id, picks).map_err(refused)
    });
    Ok(Answer(picked.await))
}

async fn test_routine(
    State(app): State<AppState>,
    Path((_, routine)): Path<(String, String)>,
) -> Result<Answer<Said>> {
    let tested = on::runner(&app, move |r| r.test(&routine, now())).await;
    Ok(Answer(tested.map(Said::new)))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/personas/{id}/panel", get(get_panel))
        .route("/personas/{id}/chat", get(chat_open))
        .route("/personas/{id}/teach", post(teach))
        .route("/personas/{id}/library", post(add_skill))
        .route("/personas/{id}/connectors", put(pick))
        .route("/personas/{id}/routines/{routine}/test", post(test_routine))
}
