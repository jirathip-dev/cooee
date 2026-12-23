//! Secrets: the saved names (`GET /secrets`, never values), and viewing, saving and removing one, each behind a
//! Face ID passkey assertion (`POST /secrets/{view,set,remove}`).

use std::path::PathBuf;

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use cooee_core::{
    api::{Said, SecretCall, SecretList, SecretValue},
    mcp, secrets,
};

use crate::{
    http::{ApiError, AppState, Json, Paired, Result, facts, now},
    routing::{get, post},
};

fn failed(why: impl std::fmt::Display) -> ApiError {
    ApiError::said(StatusCode::INTERNAL_SERVER_ERROR, why.to_string())
}

async fn keychain<T: Send + 'static>(
    app: &AppState,
    f: impl FnOnce(PathBuf) -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    let data = app.data.0.clone();
    match tokio::task::spawn_blocking(move || f(data)).await {
        Ok(done) => done.map_err(failed),
        Err(e) => Err(failed(e)),
    }
}

async fn secrets_list(State(app): State<AppState>, _: Paired) -> Result<Json<SecretList>> {
    let secrets = keychain(&app, |data| secrets::list(&data)).await?;
    Ok(Json(SecretList { secrets }))
}

/// Checks `c`'s passkey (used up): a 403 when it has none or it fails.
fn proved(app: &AppState, headers: &HeaderMap, c: &mut SecretCall) -> Result<()> {
    let forbidden = |why: &str| ApiError::said(StatusCode::FORBIDDEN, why);
    let Some(p) = c.passkey.take() else {
        return Err(forbidden("This needs Face ID."));
    };
    match app
        .pairing
        .assert(&app.devices(), &facts(headers), &p, now())?
    {
        Ok(()) => Ok(()),
        Err(why) => Err(forbidden(why)),
    }
}

async fn secrets_view(
    State(app): State<AppState>,
    headers: HeaderMap,
    _: Paired,
    Json(mut c): Json<SecretCall>,
) -> Result<Json<SecretValue>> {
    proved(&app, &headers, &mut c)?;
    match keychain(&app, move |data| secrets::get(&data, &c.key)).await? {
        Some(value) => Ok(Json(SecretValue { value })),
        None => Err(ApiError::said(StatusCode::NOT_FOUND, "No such secret.")),
    }
}

/// Whether `key` names a variable, a persona's variable, or a connector's sign-in is refused (that is the
/// connectors' own).
fn settable(key: &str) -> bool {
    let name = key.split_once('.').map_or(key, |(persona, name)| {
        if persona.is_empty() || persona == "connector" {
            ""
        } else {
            name
        }
    });
    mcp::var(name)
}

async fn secrets_set(
    State(app): State<AppState>,
    headers: HeaderMap,
    _: Paired,
    Json(mut c): Json<SecretCall>,
) -> Result<Json<Said>> {
    let bad = |why: &str| ApiError::said(StatusCode::BAD_REQUEST, why);
    if !settable(&c.key) {
        return Err(bad(
            "Name it like a variable, FLIGHTS_KEY, or persona.FLIGHTS_KEY.",
        ));
    }
    let value = c.value.take().unwrap_or_default();
    if value.is_empty() || value.contains(['\n', '\r']) {
        return Err(bad("A secret is one line."));
    }
    proved(&app, &headers, &mut c)?;
    keychain(&app, move |data| secrets::set(&data, &c.key, &value)).await?;
    Ok(Json(Said::new("saved")))
}

async fn secrets_remove(
    State(app): State<AppState>,
    headers: HeaderMap,
    _: Paired,
    Json(mut c): Json<SecretCall>,
) -> Result<Json<Said>> {
    proved(&app, &headers, &mut c)?;
    keychain(&app, move |data| secrets::remove(&data, &c.key)).await?;
    Ok(Json(Said::new("removed")))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/secrets", get(secrets_list))
        .route("/secrets/view", post(secrets_view))
        .route("/secrets/set", post(secrets_set))
        .route("/secrets/remove", post(secrets_remove))
}

#[cfg(test)]
mod tests {
    use super::settable;

    #[test]
    fn a_variable_or_a_personas_variable_is_settable_and_a_connector_sign_in_is_not() {
        assert!(settable("FLIGHTS_KEY"));
        assert!(settable("coder.FLIGHTS_KEY"));
        assert!(!settable("connector.linear.main"));
        assert!(!settable(".FLIGHTS_KEY"));
        assert!(!settable("not a var"));
    }
}
