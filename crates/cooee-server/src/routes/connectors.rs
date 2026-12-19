//! The connectors: the Connectors sheet (`GET /connectors`, which also carries what legacy's connectors screen
//! showed), adding a catalogue entry, removing one, signing an account in (a pasted token, the owner's own OAuth
//! client, the open `/connectors/callback` an OAuth sign-in comes back to) and out, a flow's state, and
//! `/mcp/agent/rpc`, a thread's JSON-RPC to a remote server it was granted.

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::HeaderMap,
    response::Response,
    routing::{delete, get, post},
};
use cooee_core::{
    api::{
        AccountRef, ConnectorAdd, ConnectorAdded, ConnectorSignIn, ConnectorsSheet, FlowState,
        OwnerClient, Piped, Said, SignInStart, TokenPaste,
    },
    connectors::{Call, Connectors},
    mcp::Server,
};
use serde::Deserialize;
use serde_json::Value;

use super::on;
use crate::{
    Hub,
    http::{Answer, ApiError, AppState, Json, Result, bearer, header, now, plain},
    recipe::profiles,
};

fn server(hub: &Hub, name: &str) -> Result<Server, String> {
    let list = hub.mcp().map_err(|e| e.to_string())?;
    list.into_iter()
        .find(|s| s.name == name)
        .ok_or_else(|| format!("there is no connector {name}"))
}

async fn list(State(app): State<AppState>) -> Result<Answer<ConnectorsSheet>> {
    let (data, config) = (app.data.0.clone(), app.data.1.clone());
    let listed = on::connectors(&app, move |hub, c| {
        let personas = profiles((&data, config.as_deref()));
        c.list(&hub.mcp().map_err(|e| e.to_string())?, &personas)
    });
    Ok(Answer(listed.await))
}

fn added(hub: &Hub, name: String) -> Result<ConnectorAdded, String> {
    cooee_core::connectors::entry(&name).ok_or_else(|| format!("the catalogue has no {name}"))?;
    hub.edit_mcp(|list| match list.iter().find(|s| s.name == name) {
        Some(s) if s.catalogue => Ok(String::new()),
        Some(_) => Err(format!("there is a server {name} already")),
        None => {
            list.push(Server {
                name: name.clone(),
                kind: "stdio".to_owned(),
                enabled: true,
                catalogue: true,
                ..Server::default()
            });
            Ok(String::new())
        }
    })
    .map_err(|e| e.to_string())?;
    Ok(ConnectorAdded {
        name,
        reviewed: true,
    })
}

async fn add(
    State(app): State<AppState>,
    Json(a): Json<ConnectorAdd>,
) -> Result<Answer<ConnectorAdded>> {
    Ok(Answer(
        on::connectors(&app, move |hub, _| added(hub, a.catalogue)).await,
    ))
}

async fn remove(State(app): State<AppState>, Path(name): Path<String>) -> Result<Answer<Said>> {
    let removed = on::connectors(&app, move |hub, c| {
        server(hub, &name)?;
        c.forget(&name)?;
        hub.edit_mcp(|list| {
            list.retain(|s| s.name != name);
            Ok(format!("Removed {name}; its accounts are signed out."))
        })
        .map_err(|e| e.to_string())
    });
    Ok(Answer(removed.await.map(Said::new)))
}

async fn signin(
    State(app): State<AppState>,
    Path(name): Path<String>,
    headers: HeaderMap,
    Json(b): Json<ConnectorSignIn>,
) -> Result<Answer<SignInStart>> {
    let host = header(&headers, "host").unwrap_or_default().to_owned();
    let started = on::connectors(&app, move |hub, c| {
        c.signin(&server(hub, &name)?, &b.account, (&b.origin, &host), now())
    });
    Ok(Answer(started.await))
}

async fn token(
    State(app): State<AppState>,
    Path(name): Path<String>,
    Json(b): Json<TokenPaste>,
) -> Result<Answer<Said>> {
    let pasted = on::connectors(&app, move |_, c| c.paste(&name, &b.flow, &b.value, now()));
    Ok(Answer(pasted.await.map(Said::new)))
}

async fn client(
    State(app): State<AppState>,
    Path(name): Path<String>,
    Json(b): Json<OwnerClient>,
) -> Result<Answer<Said>> {
    let added = on::connectors(&app, move |hub, c| {
        c.add_client(&server(hub, &name)?, &b.id, b.secret.as_deref())
    });
    Ok(Answer(added.await.map(Said::new)))
}

async fn flow(State(app): State<AppState>, Path(id): Path<String>) -> Result<Json<FlowState>> {
    let found = app.connectors.flow(&id, now());
    found
        .map(Json)
        .ok_or_else(|| ApiError::said(axum::http::StatusCode::NOT_FOUND, "no such sign-in"))
}

async fn signout(
    State(app): State<AppState>,
    Path(name): Path<String>,
    Json(b): Json<AccountRef>,
) -> Result<Answer<Said>> {
    let out = on::connectors(&app, move |hub, c| {
        server(hub, &name)?;
        c.signout(&name, &b.account)
    });
    Ok(Answer(out.await.map(Said::new)))
}

/// The sign-in server's redirect back: a query, as OAuth sends it.
#[derive(Default, Deserialize)]
struct Back {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

async fn callback(
    State(app): State<AppState>,
    q: Result<Query<Back>, QueryRejection>,
) -> Result<Response> {
    let q = q.map_or_else(|_| Back::default(), |Query(q)| q);
    let c = Arc::clone(&app.connectors);
    let ended = tokio::task::spawn_blocking(move || {
        let outcome = match (&q.code, &q.error) {
            (_, Some(e)) => Err(e.as_str()),
            (Some(code), None) => Ok(code.as_str()),
            (None, None) => return None,
        };
        c.callback(q.state.as_deref()?, outcome, now())
    });
    match ended.await.ok().flatten() {
        Some(id) => Ok(Response::builder()
            .status(302)
            .header("Location", format!("cooee://connector?flow={id}"))
            .body(Body::empty())?),
        None => plain(
            400,
            "This sign-in is unknown, used or over 10 minutes old: start it again from the app.",
        ),
    }
}

/// Thread `thread`'s message `msg` to `server`, through the hub's grant: a `tools/call` is checked again and a
/// write raises its card in the thread.
fn piped(
    hub: &Hub,
    c: &Connectors,
    (thread, token): (&str, &str),
    p: &Piped,
) -> Result<Vec<Value>, String> {
    let (persona, pick, s) = hub
        .granted(thread, token, &p.server)
        .map_err(|e| e.to_string())?;
    let check = |tool: &str| {
        hub.call((thread, token), (&p.server, tool))
            .map_err(|e| e.to_string())
    };
    let raise = |t: &str, what: (String, String), allowed| {
        hub.ask_card(t, what, allowed)
            .map(drop)
            .map_err(|e| e.to_string())
    };
    let call = Call {
        thread,
        persona: &persona,
        pick: &pick,
        server: &s,
        check: &check,
        raise: &raise,
    };
    c.rpc(&call, &p.message, now())
}

async fn rpc(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(p): Json<Piped>,
) -> Result<Response> {
    let token = bearer(&headers);
    let got = on::connectors(&app, move |hub, c| piped(hub, c, (&p.thread, &token), &p));
    match got.await {
        Ok(all) => Ok(Response::builder()
            .header("Content-Type", "application/x-ndjson")
            .body(Body::from(
                all.iter().map(|m| m.to_string() + "\n").collect::<String>(),
            ))?),
        Err(e) => plain(400, &e.to_string()),
    }
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/connectors", get(list).post(add))
        .route("/connectors/{id}", delete(remove))
        .route("/connectors/{id}/signin", post(signin))
        .route("/connectors/{id}/token", post(token))
        .route("/connectors/{id}/client", post(client))
        .route("/connectors/flows/{id}", get(flow))
        .route("/connectors/{id}/signout", post(signout))
        .route("/connectors/callback", get(callback))
        .route("/mcp/agent/rpc", post(rpc))
}
