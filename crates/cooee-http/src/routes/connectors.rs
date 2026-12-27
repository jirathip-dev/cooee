use std::{path::Path as Folder, sync::Arc};

use axum::{
    Router,
    body::Body,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::HeaderMap,
    response::Response,
};
use cooee_core::{
    agents,
    api::{
        AccountRef, ConnectorAdd, ConnectorAdded, ConnectorSignIn, ConnectorsSheet, FlowState,
        OwnerClient, Piped, Said, SignInStart, TokenPaste,
    },
    connectors::{Call, Connectors, HttpsUrl, Name},
    mcp::{COOEE, Server},
};
use serde::Deserialize;
use serde_json::Value;

use super::on;
use crate::{
    Hub,
    http::{Answer, ApiError, AppState, Json, Result, bearer, header, now, plain},
    recipe::profiles,
    routing::{delete, get, post},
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

fn url_host_slug(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some(inner) = authority.strip_prefix('[') {
        inner.split(']').next().unwrap_or_default()
    } else {
        authority.rsplit_once(':').map_or(authority, |(h, _)| h)
    };
    let mut slug = String::new();
    for ch in host.chars() {
        let c = ch.to_ascii_lowercase();
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-');
    let capped: String = trimmed.chars().take(40).collect();
    let capped = capped.trim_end_matches('-');
    if capped.is_empty() || capped == COOEE {
        "custom".to_owned()
    } else {
        capped.to_owned()
    }
}

fn url_transport(url: &str) -> &'static str {
    let rest = url.split_once("://").map_or("", |(_, r)| r);
    let path = rest.find('/').map_or("", |i| &rest[i..]);
    let path = path.split(['?', '#']).next().unwrap_or_default();
    if path.trim_end_matches('/').ends_with("/sse") {
        "sse"
    } else {
        "http"
    }
}

fn pick_url_name(list: &[Server], base: &str) -> Result<String, String> {
    if !list.iter().any(|s| s.name == base) {
        return Ok(base.to_owned());
    }
    for n in 2..=99 {
        let suffix = format!("-{n}");
        let prefix: String = base.chars().take(40 - suffix.len()).collect();
        let candidate = format!("{}{suffix}", prefix.trim_end_matches('-'));
        if !list.iter().any(|s| s.name == candidate) {
            return Ok(candidate);
        }
    }
    Err(format!("there is a server {base} already"))
}

fn added_url(hub: &Hub, raw_url: &str, raw_name: Option<&str>) -> Result<ConnectorAdded, String> {
    let url = HttpsUrl::try_from(raw_url.trim().to_owned())?;
    let explicit = raw_name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(Name::try_from)
        .transpose()?
        .map(|n| n.as_str().to_owned());
    let kind = url_transport(url.as_str()).to_owned();
    let name = hub
        .edit_mcp(|list| {
            if let Some(existing) = list.iter().find(|s| !s.catalogue && s.url == url.as_str()) {
                return Ok(existing.name.clone());
            }
            let chosen = match &explicit {
                Some(n) if list.iter().any(|s| s.name == *n) => {
                    return Err(format!("there is a server {n} already"));
                }
                Some(n) => n.clone(),
                None => pick_url_name(list, &url_host_slug(url.as_str()))?,
            };
            list.push(Server {
                name: chosen.clone(),
                kind,
                url: url.as_str().to_owned(),
                enabled: true,
                catalogue: false,
                ..Server::default()
            });
            Ok(chosen)
        })
        .map_err(|e| e.to_string())?;
    Ok(ConnectorAdded {
        name,
        reviewed: false,
    })
}

async fn add(
    State(app): State<AppState>,
    Json(a): Json<ConnectorAdd>,
) -> Result<Answer<ConnectorAdded>> {
    let url = a.url.filter(|u| !u.trim().is_empty());
    Ok(Answer(
        on::connectors(&app, move |hub, _| match url.as_deref() {
            Some(u) => added_url(hub, u, a.name.as_deref()),
            None => added(hub, a.catalogue),
        })
        .await,
    ))
}

fn detach((data, config): (&Folder, Option<&Folder>), name: &str) -> Result<(), String> {
    let Some(dir) = config else {
        return Ok(());
    };
    for bot in profiles((data, config)) {
        if bot.mcp.iter().any(|p| p.server == name) {
            agents::unpick(dir, data, &bot.id, name).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

async fn remove(State(app): State<AppState>, Path(name): Path<String>) -> Result<Answer<Said>> {
    let (data, config) = (app.data.0.clone(), app.data.1.clone());
    let removed = on::connectors(&app, move |hub, c| {
        server(hub, &name)?;
        c.forget(&name)?;
        detach((&data, config.as_deref()), &name)?;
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

#[derive(Default, Deserialize)]
pub(crate) struct Back {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
}

pub(crate) async fn callback(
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

fn piped(
    hub: &Hub,
    c: &Connectors,
    (thread, token): (&str, &str),
    p: &Piped,
) -> Result<Vec<Value>, String> {
    let (persona, pick, s) = hub
        .granted(thread, token, &p.server)
        .map_err(|e| e.to_string())?;
    let granted = || {
        let now = hub.granted(thread, token, &p.server);
        now.map(|(_, pick, s)| (pick, s)).map_err(|e| e.to_string())
    };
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
        granted: &granted,
        check: &check,
        raise: &raise,
    };
    c.rpc(&call, &p.message, &now)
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
        .route("/connectors", get(list).merge(post(add)))
        .route("/connectors/{id}", delete(remove))
        .route("/connectors/{id}/signin", post(signin))
        .route("/connectors/{id}/token", post(token))
        .route("/connectors/{id}/client", post(client))
        .route("/connectors/flows/{id}", get(flow))
        .route("/connectors/{id}/signout", post(signout))
        .route("/mcp/agent/rpc", post(rpc))
}
