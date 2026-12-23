//! A persona's skills: list, add, read, replace and remove one (`/personas/{id}/skills[/{name}]`), fetch one from a
//! link (`/personas/{id}/skill-link`), and bring a thread's persona's library skills up to date.

use std::io;

use axum::{
    Router,
    extract::{Path, State},
};
use cooee_core::{
    agents,
    api::{Empty, FetchedSkill, SkillDraft, SkillEntry, SkillLink},
    skills::{self, Link, Name, Skill},
};

use super::settings_io::on_personas;
use crate::{
    http::{Answer, AppState, Json, Paired, Result, blocking, threads},
    recipe::refused,
    routing::{delete, get, post, put},
};

fn skill(d: &SkillDraft) -> io::Result<Skill> {
    let name: Name = d.name.parse().map_err(skills::io_err)?;
    Skill::new(name, &d.description, &d.body)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))
}

fn folder(config: &std::path::Path, id: &str) -> io::Result<skills::Folder> {
    Ok(skills::folder(&agents::home(config, id)?))
}

async fn skill_list(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<Vec<SkillEntry>>> {
    on_personas(&app, move |_, c| {
        let listed = folder(c, &id)?.list().map_err(skills::io_err)?;
        Ok(listed.skills.into_iter().map(skills::entry).collect())
    })
    .await
}

async fn skill_add(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(d): Json<SkillDraft>,
) -> Result<Answer<SkillDraft>> {
    on_personas(&app, move |_, c| {
        let skill = skill(&d)?;
        folder(c, &id)?.save(&skill, None).map_err(skills::io_err)?;
        Ok(skills::draft(&skill))
    })
    .await
}

async fn skill_get(
    State(app): State<AppState>,
    _: Paired,
    Path((id, name)): Path<(String, String)>,
) -> Result<Answer<SkillDraft>> {
    on_personas(&app, move |_, c| {
        let name: Name = name.parse().map_err(skills::io_err)?;
        let skill = folder(c, &id)?.read(&name).map_err(skills::io_err)?;
        Ok(skills::draft(&skill))
    })
    .await
}

async fn skill_put(
    State(app): State<AppState>,
    _: Paired,
    Path((id, name)): Path<(String, String)>,
    Json(d): Json<SkillDraft>,
) -> Result<Answer<SkillDraft>> {
    on_personas(&app, move |_, c| {
        let replaces: Name = name.parse().map_err(skills::io_err)?;
        let skill = skill(&d)?;
        let saved = folder(c, &id)?.save(&skill, Some(&replaces));
        saved.map_err(skills::io_err)?;
        Ok(skills::draft(&skill))
    })
    .await
}

async fn skill_delete(
    State(app): State<AppState>,
    _: Paired,
    Path((id, name)): Path<(String, String)>,
) -> Result<Answer<Empty>> {
    on_personas(&app, move |_, c| {
        let name: Name = name.parse().map_err(skills::io_err)?;
        folder(c, &id)?.remove(&name).map_err(skills::io_err)?;
        Ok(Empty {})
    })
    .await
}

async fn skill_link(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
    Json(l): Json<SkillLink>,
) -> Result<Answer<FetchedSkill>> {
    let work = app.data.0.join("skills-fetch");
    on_personas(&app, move |_, c| {
        let folder = folder(c, &id)?;
        let link: Link = l.link.parse().map_err(skills::io_err)?;
        let pin = l.commit.as_deref().map(str::parse).transpose();
        let pin = pin.map_err(skills::io_err)?;
        let got = link
            .fetch(&skills::fetch(&work), pin.as_ref(), folder.limit())
            .map_err(skills::io_err)?;
        match pin {
            Some(_) => got.save(&folder),
            None => folder.check(&got.skill, None).map(drop),
        }
        .map_err(skills::io_err)?;
        Ok(FetchedSkill::from(got))
    })
    .await
}

async fn skill_update(
    State(app): State<AppState>,
    _: Paired,
    Path(id): Path<String>,
) -> Result<Answer<Vec<String>>> {
    let index = app.config.skill_index.clone();
    let work = app.data.0.join("skills-fetch");
    let done = blocking(&app.hub, move |hub| {
        let lib = skills::library(index.as_deref()).map_err(refused)?;
        hub.update_skills(&id, &lib, &work)
    });
    Ok(Answer(done.await))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/personas/{id}/skills",
            get(skill_list).merge(post(skill_add)),
        )
        .route("/personas/{id}/skill-link", post(skill_link))
        .route(
            "/personas/{id}/skills/{name}",
            get(skill_get)
                .merge(put(skill_put))
                .merge(delete(skill_delete)),
        )
        .merge(threads(
            Router::new().route("/threads/{id}/skills/update", post(skill_update)),
        ))
}
