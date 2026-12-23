//! The threads (legacy `routes/threads.rs`): the list and Home (`/threads`, `/home`), starting one, a thread's
//! page and its live extras (`/threads/{id}/messages`, `/threads/{id}/alive`), its files, and search. A thread's
//! turns are in [`turns`], its settings in [`meta`], its event streams in [`super::events`].

mod meta;
mod turns;

use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue},
    response::{IntoResponse, Response},
};
use cooee_core::{
    Summary,
    api::{Alive, Created, Find, Home, PersonaRow, Slice, SliceQuery, Start},
    history::Hit,
};

use crate::{
    Hub,
    gate::not_modified,
    http::{
        Answer, AppState, Json, Result, blocking, if_none_match, inline_media, off, plain, threads,
    },
    routing::{get, post},
};

async fn messages(
    State(app): State<AppState>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Query(q): Query<SliceQuery>,
) -> Result<Response> {
    let before = q.before.unwrap_or(50).min(500);
    let after = q.after.unwrap_or(0).min(500);
    let newest = q.around.is_none();
    if newest
        && let Some(cursor) = if_none_match(&headers)
            .into_iter()
            .find(|c| app.hub.unchanged_since(&id, c))
    {
        return not_modified(cursor);
    }
    let slice: Result<Slice, _> =
        blocking(&app.hub, move |hub| hub.slice(&id, q.around, before, after)).await;
    let tag = slice
        .as_ref()
        .ok()
        .filter(|_| newest)
        .map(|s| format!("\"{}\"", s.cursor));
    let mut response = Answer(slice).into_response();
    if let Some(tag) = tag {
        response
            .headers_mut()
            .insert("etag", HeaderValue::try_from(tag)?);
    }
    Ok(response)
}

async fn list(State(app): State<AppState>) -> Result<Answer<Vec<Summary>>> {
    Ok(Answer(blocking(&app.hub, |hub| Ok(hub.list())).await))
}

/// Home's rows: legacy `/screens/home`'s data, typed.
pub(crate) fn home_of(hub: &Hub) -> Home {
    let threads = hub.list();
    let all = hub.personas();
    let personas = all.iter().map(|p| {
        let open = threads.iter().filter(|t| !t.archived && t.persona == p.id);
        let unread = open.map(|t| t.unseen).sum();
        PersonaRow {
            persona: p.clone(),
            unread,
        }
    });
    let personas = personas.collect();
    Home { threads, personas }
}

async fn home(State(app): State<AppState>) -> Result<Answer<Home>> {
    Ok(Answer(blocking(&app.hub, |hub| Ok(home_of(hub))).await))
}

async fn create(State(app): State<AppState>, Json(new): Json<Start>) -> Result<Answer<Created>> {
    let t = app.turns();
    let id = off(move || crate::turns::start(&t, new)).await;
    Ok(Answer(id.map(|id| Created { id })))
}

async fn alive(State(app): State<AppState>, Path(id): Path<String>) -> Result<Answer<Alive>> {
    Ok(Answer(blocking(&app.hub, move |hub| hub.alive(&id)).await))
}

async fn file(
    State(app): State<AppState>,
    Path((id, name)): Path<(String, String)>,
) -> Result<Response> {
    let found = blocking(&app.hub, move |hub| hub.file(&id, &name)).await;
    let Ok(path) = found else {
        return plain(404, "No such file.");
    };
    let kind = inline_media(&path);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path)).await??;
    let r = Response::builder()
        .header("Content-Type", kind.unwrap_or("application/octet-stream"))
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "sandbox")
        .header("Cache-Control", "private, max-age=31536000, immutable");
    let r = if kind.is_none() {
        r.header("Content-Disposition", "attachment")
    } else {
        r
    };
    Ok(r.body(Body::from(bytes))?)
}

async fn search(State(app): State<AppState>, Query(f): Query<Find>) -> Result<Answer<Vec<Hit>>> {
    Ok(Answer(blocking(&app.hub, move |hub| hub.find(&f.q)).await))
}

pub(super) fn routes() -> Router<AppState> {
    let mine = Router::new()
        .route("/threads", get(list).merge(post(create)))
        .route("/home", get(home))
        .route("/search", get(search))
        .route("/threads/{id}/messages", get(messages))
        .route("/threads/{id}/alive", get(alive))
        .route("/threads/{id}/files/{name}", get(file));
    threads(mine.merge(turns::routes()).merge(meta::routes()))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::http::inline_media;

    #[test]
    fn inline_media_classifies_images_and_audio_but_not_mp4_video() {
        assert_eq!(inline_media(Path::new("photo.PNG")), Some("image/png"));
        assert_eq!(inline_media(Path::new("voice-5s.m4a")), Some("audio/mp4"));
        assert_eq!(inline_media(Path::new("clip.wav")), Some("audio/wav"));
        assert_eq!(inline_media(Path::new("clip.caf")), Some("audio/x-caf"));
        assert_eq!(inline_media(Path::new("clip.aac")), Some("audio/aac"));
        assert_eq!(inline_media(Path::new("movie.mp4")), None);
        assert_eq!(inline_media(Path::new("report.pdf")), None);
    }
}
