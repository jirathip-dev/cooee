use std::{io, sync::Arc};

use axum::{Router, extract::State, http::StatusCode};
use cooee_core::{
    activity::Overview,
    api::{ActivityToken, ApnsToken, Said},
};

use crate::{
    Category, Hub, Level, Note,
    http::{ApiError, AppState, Json, Paired, Result},
    routing::{delete, get, post},
};

fn saved(done: io::Result<()>, said: &str) -> Result<Json<Said>> {
    match done {
        Ok(()) => Ok(Json(Said::new(said))),
        Err(e) if e.kind() == io::ErrorKind::InvalidInput => {
            Err(ApiError::said(StatusCode::BAD_REQUEST, e.to_string()))
        }
        Err(e) => Err(ApiError::said(
            StatusCode::INTERNAL_SERVER_ERROR,
            e.to_string(),
        )),
    }
}

async fn apns_add(
    State(hub): State<Arc<Hub>>,
    me: Paired,
    Json(t): Json<ApnsToken>,
) -> Result<Json<Said>> {
    let me = me.0.id;
    let done = tokio::task::spawn_blocking(move || hub.push().register_apns(&me, &t.token, t.env));
    saved(done.await?, "alerts on")
}

async fn apns_remove(
    State(hub): State<Arc<Hub>>,
    me: Paired,
    Json(t): Json<ApnsToken>,
) -> Result<Json<Said>> {
    let (me, token) = (me.0.id, t.token.to_ascii_lowercase());
    let done = tokio::task::spawn_blocking(move || hub.push().unsubscribe(&me, &token));
    saved(done.await?.map(drop), "alerts off")
}

async fn activity_add(
    State(hub): State<Arc<Hub>>,
    me: Paired,
    Json(t): Json<ActivityToken>,
) -> Result<Json<Said>> {
    let me = me.0.id;
    let push = move || {
        hub.push()
            .register_activity(&me, &t.token, t.activity, t.env)
    };
    saved(tokio::task::spawn_blocking(push).await?, "live activity on")
}

async fn activity_remove(State(hub): State<Arc<Hub>>, me: Paired) -> Result<Json<Said>> {
    let me = me.0.id;
    let push = move || hub.push().unregister_activity(&me);
    saved(
        tokio::task::spawn_blocking(push).await?,
        "live activity off",
    )
}

async fn glance(State(hub): State<Arc<Hub>>, _: Paired) -> Result<Json<Overview>> {
    Ok(Json(
        tokio::task::spawn_blocking(move || hub.overview()).await?,
    ))
}

async fn island(State(hub): State<Arc<Hub>>, _: Paired) -> Result<Json<Overview>> {
    Ok(Json(
        tokio::task::spawn_blocking(move || hub.island(true)).await?,
    ))
}

async fn island_gone(State(hub): State<Arc<Hub>>, _: Paired) -> Result<Json<Overview>> {
    Ok(Json(
        tokio::task::spawn_blocking(move || hub.island(false)).await?,
    ))
}

async fn push_endpoints(State(hub): State<Arc<Hub>>, me: Paired) -> Json<Vec<String>> {
    Json(hub.push().endpoints(&me.0.id))
}

async fn push_test(State(hub): State<Arc<Hub>>, me: Paired) -> Result<Json<Said>> {
    let me = me.0.id;
    if hub.push().endpoints(&me).is_empty() {
        let why = "Alerts are off on this device: turn them on first.";
        return Err(ApiError::said(StatusCode::BAD_REQUEST, why));
    }
    let note = Note {
        title: "cooee".to_owned(),
        body: "alerts are on".to_owned(),
        tag: "test".to_owned(),
        url: "/".to_owned(),
        item: 0,
        category: Category::Open,
        level: Level::Active,
        ask: None,
    };
    hub.push().send_to(Some(&me), &note);
    Ok(Json(Said::new("test alert sent")))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/push/apns", post(apns_add).merge(delete(apns_remove)))
        .route(
            "/push/activity",
            post(activity_add).merge(delete(activity_remove)),
        )
        .route("/glance", get(glance))
        .route("/island", post(island).merge(delete(island_gone)))
        .route("/push/endpoints", get(push_endpoints))
        .route("/push/test", post(push_test))
}
