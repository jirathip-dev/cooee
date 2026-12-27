use std::{io, path::Path};

use axum::{
    Router,
    extract::{Path as Segment, State},
};
use cooee_core::{
    agents,
    api::{Empty, FetchedSkill, SkillDraft, SkillEntry, SkillLink},
    skills::{self, Link, Name},
};

use super::settings_io::on_personas;
use crate::{
    http::{Answer, AppState, Json, Paired, Result, blocking, threads},
    recipe::refused,
    routing::{delete, get, post, put},
};

fn folder(config: &Path, id: &str) -> io::Result<skills::Shelf> {
    Ok(skills::folder(&agents::home(config, id)?))
}

fn change<T>(
    (config, id): (&Path, &str),
    f: impl FnOnce(&skills::Folder) -> Result<T, skills::Error>,
) -> io::Result<T> {
    skills::change(&agents::home(config, id)?, f).map_err(skills::io_err)
}

async fn skill_list(
    State(app): State<AppState>,
    _: Paired,
    Segment(id): Segment<String>,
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
    Segment(id): Segment<String>,
    Json(d): Json<SkillDraft>,
) -> Result<Answer<SkillDraft>> {
    on_personas(&app, move |_, c| {
        let skill = skills::made(&d)?;
        change((c, &id), |to| to.save(&skill, None))?;
        Ok(skills::draft(&skill))
    })
    .await
}

async fn skill_get(
    State(app): State<AppState>,
    _: Paired,
    Segment((id, name)): Segment<(String, String)>,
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
    Segment((id, name)): Segment<(String, String)>,
    Json(d): Json<SkillDraft>,
) -> Result<Answer<SkillDraft>> {
    on_personas(&app, move |_, c| {
        let replaces: Name = name.parse().map_err(skills::io_err)?;
        let skill = skills::made(&d)?;
        change((c, &id), |to| to.save(&skill, Some(&replaces)))?;
        Ok(skills::draft(&skill))
    })
    .await
}

async fn skill_delete(
    State(app): State<AppState>,
    _: Paired,
    Segment((id, name)): Segment<(String, String)>,
) -> Result<Answer<Empty>> {
    on_personas(&app, move |_, c| {
        let name: Name = name.parse().map_err(skills::io_err)?;
        change((c, &id), |to| to.remove(&name))?;
        Ok(Empty {})
    })
    .await
}

async fn skill_link(
    State(app): State<AppState>,
    _: Paired,
    Segment(id): Segment<String>,
    Json(l): Json<SkillLink>,
) -> Result<Answer<FetchedSkill>> {
    let work = app.data.0.join("skills-fetch");
    on_personas(&app, move |_, c| {
        let home = agents::home(c, &id)?;
        let folder = skills::folder(&home);
        let link: Link = l.link.parse().map_err(skills::io_err)?;
        let pin = l.commit.as_deref().map(str::parse).transpose();
        let pin = pin.map_err(skills::io_err)?;
        let got = link
            .fetch(&skills::fetch(&work), pin.as_ref(), folder.limit())
            .map_err(skills::io_err)?;
        match pin {
            Some(_) => skills::change(&home, |to| got.save(to)),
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
    Segment(id): Segment<String>,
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
