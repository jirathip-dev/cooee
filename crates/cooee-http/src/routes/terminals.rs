//! Shed Terminal routes (`/terminals`, `/terminals/unlock`, `/terminals/shell`, `/terminals/{name}/*`): enforces
//! per-device passkey unlock (10-minute idle TTL), lists running shed terminals (owner shells first, agents
//! read-only, login terminals hidden), starts/closes owner shells, sends input/keys/resize, snapshots screen, and
//! streams live `screen` SSE updates.

use std::{
    collections::BTreeMap,
    convert::Infallible,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::sse::{Event, KeepAlive, Sse},
};
use cooee_core::{
    Calls as _, Shed, ShedError, Streamed,
    api::{
        Empty, Said, TerminalInput, TerminalKeys, TerminalNamed, TerminalResize, TerminalScreen,
        TerminalShell, TerminalUpdate, codec,
    },
    pairing::Assertion,
    shed_proto::{ErrorCode, LsParams, Method, RunParams, TerminalInfo, flow},
};
use futures_util::{Stream, stream};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::{
    http::{ApiError, AppState, Json, Paired, Result, facts, now},
    routing::{get, post},
};

const OWNER: &str = "cooee.owner";
const LOGIN: &str = "cooee-login";
const WATCH_TICK: Duration = Duration::from_secs(15);
static NEXT_SHELL: AtomicU64 = AtomicU64::new(0);

fn valid_name(name: &str) -> Result<&str> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    ok.then_some(name)
        .ok_or_else(|| ApiError::said(StatusCode::BAD_REQUEST, "No such terminal name."))
}

fn shed_err(e: &ShedError) -> ApiError {
    if e.code() == Some(ErrorCode::NoSuchTerminal) {
        ApiError::said(StatusCode::NOT_FOUND, "That terminal is gone.")
    } else {
        ApiError::said(
            StatusCode::BAD_GATEWAY,
            format!("shed couldn't do that: {e}"),
        )
    }
}

fn require_unlocked(app: &AppState, me: &Paired) -> Result<()> {
    app.pairing
        .touch_terminal(&me.0.id, now())
        .then_some(())
        .ok_or_else(|| ApiError::said(StatusCode::FORBIDDEN, "Unlock with the passkey first."))
}

fn visible_shell(shed: &Shed, name: &str) -> Result<TerminalInfo> {
    let t = shed.get(name).map_err(|e| shed_err(&e))?;
    (!t.labels.contains_key(LOGIN))
        .then_some(t)
        .ok_or_else(|| ApiError::said(StatusCode::NOT_FOUND, "That terminal is gone."))
}

fn owner_shell(shed: &Shed, name: &str) -> Result<()> {
    let t = visible_shell(shed, name)?;
    t.labels
        .get(OWNER)
        .is_some_and(|v| v == "1")
        .then_some(())
        .ok_or_else(|| {
            ApiError::said(
                StatusCode::FORBIDDEN,
                "Read-only: that is an agent's terminal.",
            )
        })
}

fn list_shells(shed: &Shed) -> Result<Vec<TerminalShell>> {
    let mut out = Vec::new();
    for t in shed.ls(&LsParams::default()).map_err(|e| shed_err(&e))? {
        if t.labels.contains_key(LOGIN) {
            continue;
        }
        let owner = t.labels.get(OWNER).is_some_and(|v| v == "1");
        let running = matches!(t.flow.state, flow::Life::Starting | flow::Life::Running);
        if !running {
            if owner {
                shed.close(&t.name).ok();
            }
            continue;
        }
        out.push(TerminalShell {
            name: t.name,
            owner,
            cmd: t.cmd.join(" "),
            state: t.reported.map(|r| r.state),
        });
    }
    out.sort_by(|a, b| {
        b.owner.cmp(&a.owner).then_with(|| {
            if a.owner {
                b.name.cmp(&a.name)
            } else {
                a.name.cmp(&b.name)
            }
        })
    });
    Ok(out)
}

fn run_on_shed<T: Send + 'static>(
    app: &AppState,
    f: impl FnOnce(&Shed) -> Result<T> + Send + 'static,
) -> impl std::future::Future<Output = Result<T>> + Send {
    let shed = app.hub.shed().clone();
    async move { tokio::task::spawn_blocking(move || f(&shed)).await? }
}

async fn unlock(
    State(app): State<AppState>,
    headers: HeaderMap,
    me: Paired,
    Json(a): Json<Assertion>,
) -> Result<Json<Said>> {
    let (pairing, devices, device) = (Arc::clone(&app.pairing), app.devices(), me.0.id);
    let verdict = tokio::task::spawn_blocking(move || {
        pairing.unlock_terminal(&devices, &facts(&headers), &device, &a, now())
    })
    .await??;
    match verdict {
        Ok(()) => Ok(Json(Said::new("unlocked"))),
        Err(why) => Err(ApiError::said(StatusCode::FORBIDDEN, why)),
    }
}

async fn list(State(app): State<AppState>, me: Paired) -> Result<Json<Vec<TerminalShell>>> {
    require_unlocked(&app, &me)?;
    Ok(Json(run_on_shed(&app, list_shells).await?))
}

async fn new_shell(State(app): State<AppState>, me: Paired) -> Result<Json<TerminalNamed>> {
    require_unlocked(&app, &me)?;
    let seq = NEXT_SHELL.fetch_add(1, Ordering::Relaxed);
    let name = format!("owner-{:x}-{seq:x}", now());
    let home = cooee_core::env_var("HOME")
        .filter(|h| !h.is_empty())
        .map_or_else(|| PathBuf::from("/"), PathBuf::from);
    let shell = cooee_core::env_var("SHELL")
        .and_then(|s| s.into_string().ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "/bin/zsh".to_owned());
    let started = name.clone();
    run_on_shed(&app, move |shed| {
        let run = RunParams {
            name: Some(name),
            labels: BTreeMap::from([(OWNER.to_owned(), "1".to_owned())]),
            cwd: home,
            cmd: vec![shell, "-l".to_owned()],
            ..RunParams::default()
        };
        shed.run(&run).map_err(|e| shed_err(&e))?;
        Ok(())
    })
    .await?;
    Ok(Json(TerminalNamed { terminal: started }))
}

async fn act(
    app: &AppState,
    me: &Paired,
    name: String,
    method: Method,
    mut params: Value,
) -> Result<Json<Empty>> {
    require_unlocked(app, me)?;
    valid_name(&name)?;
    let done = run_on_shed(app, move |shed| {
        owner_shell(shed, &name)?;
        if let Some(obj) = params.as_object_mut() {
            obj.insert("terminal".to_owned(), name.into());
        }
        shed.call_raw(method, params).map_err(|e| shed_err(&e))?;
        Ok(Empty {})
    })
    .await?;
    Ok(Json(done))
}

async fn input(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
    Json(b): Json<TerminalInput>,
) -> Result<Json<Empty>> {
    act(&app, &me, name, Method::Input, json!({ "text": b.text })).await
}

async fn keys(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
    Json(b): Json<TerminalKeys>,
) -> Result<Json<Empty>> {
    let params = json!({ "keys": b.keys });
    act(&app, &me, name, Method::TerminalKeys, params).await
}

async fn resize(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
    Json(b): Json<TerminalResize>,
) -> Result<Json<Empty>> {
    require_unlocked(&app, &me)?;
    if !(1..=500).contains(&b.cols) || !(1..=500).contains(&b.rows) {
        return Err(ApiError::said(
            StatusCode::BAD_REQUEST,
            "A size is 1 to 500 columns and rows.",
        ));
    }
    let size = json!({ "cols": b.cols, "rows": b.rows });
    act(&app, &me, name, Method::TerminalResize, size).await
}

async fn close(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
) -> Result<Json<Empty>> {
    require_unlocked(&app, &me)?;
    valid_name(&name)?;
    run_on_shed(&app, move |shed| {
        owner_shell(shed, &name)?;
        shed.close(&name).map_err(|e| shed_err(&e))?;
        Ok(())
    })
    .await?;
    Ok(Json(Empty {}))
}

async fn screen(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
) -> Result<Json<TerminalScreen>> {
    require_unlocked(&app, &me)?;
    valid_name(&name)?;
    let text = run_on_shed(&app, move |shed| {
        visible_shell(shed, &name)?;
        shed.screen(&name).map_err(|e| shed_err(&e))
    })
    .await?;
    let lines = text.lines().map(str::to_owned).collect();
    Ok(Json(TerminalScreen { lines }))
}

async fn watch(
    State(app): State<AppState>,
    me: Paired,
    Path(name): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    require_unlocked(&app, &me)?;
    valid_name(&name)?;
    let (shed, pairing, device) = (app.hub.shed().clone(), Arc::clone(&app.pairing), me.0.id);
    let updates = tokio::task::spawn_blocking(move || {
        visible_shell(&shed, &name)?;
        shed.watch(&name, WATCH_TICK).map_err(|e| shed_err(&e))
    })
    .await??;
    let (tx, rx) = mpsc::channel::<Event>(32);
    thread::spawn(move || {
        for item in updates {
            // Intentionally check without touching: quiet keepalive ticks must not extend the idle lock indefinitely.
            if !pairing.terminal_open(&device, now()) {
                tx.blocking_send(Event::default().event("locked").data("{}"))
                    .ok();
                return;
            }
            let ev = match item {
                Streamed::Item(u) => {
                    let payload = TerminalUpdate::from(u);
                    let data = codec::encode(&payload)
                        .ok()
                        .and_then(|b| String::from_utf8(b).ok())
                        .unwrap_or_else(|| "{}".to_owned());
                    Event::default().event("screen").data(data)
                }
                Streamed::Quiet => Event::default().comment("quiet"),
                _ => continue,
            };
            if tx.blocking_send(ev).is_err() {
                return;
            }
        }
        tx.blocking_send(Event::default().event("closed").data("{}"))
            .ok();
    });
    let stream = stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|ev| (Ok(ev), rx))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new()))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/terminals", get(list))
        .route("/terminals/unlock", post(unlock))
        .route("/terminals/shell", post(new_shell))
        .route("/terminals/{name}/input", post(input))
        .route("/terminals/{name}/keys", post(keys))
        .route("/terminals/{name}/resize", post(resize))
        .route("/terminals/{name}/close", post(close))
        .route("/terminals/{name}/screen", get(screen))
        .route("/terminals/{name}/watch", get(watch))
}

#[cfg(test)]
mod tests {
    use super::valid_name;

    #[test]
    fn terminal_names_reject_traversal_and_spaces() {
        assert_eq!(valid_name("owner-1a2b").unwrap(), "owner-1a2b");
        assert_eq!(valid_name("cooee_t1.a").unwrap(), "cooee_t1.a");
        for bad in ["", "..", ".hidden", "a/b", "a b", "a?b"] {
            assert!(valid_name(bad).is_err(), "{bad}");
        }
    }
}
