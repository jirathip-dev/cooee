//! Pairing a device: a typed code (`POST /pair`), a new device's request that a paired one approves with a passkey
//! (`/pair/request`, `/pair/claim`, `/pair/cancel`, `/pair/asks`, `/pair/answer`), a fresh code and its QR
//! (`/devices/pair`), and the passkeys (`/passkey/*`, `/passkeys`). A token only travels in `Set-Cookie`.

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use cooee_core::{
    Asking, Claim, Devices,
    api::{
        Challenge, ClaimRef, ClaimState, PairAnswer, PairAsked, PairCode, PairOutcome, PasskeyRef,
        PasskeyRow, Said,
    },
    label,
    pairing::{Assertion, Code, NewPasskey, Tried, digits, open_code},
};

use crate::{
    Category, Level, Note,
    http::{ApiError, AppState, Json, Paired, Result, facts, now, plain},
    routing::{get, post},
};

/// Runs `f` on the paired devices off the async runtime.
async fn store<T: Send + 'static>(
    app: &AppState,
    f: impl FnOnce(&Devices) -> std::io::Result<T> + Send + 'static,
) -> Result<T> {
    let devices = app.devices();
    Ok(tokio::task::spawn_blocking(move || f(&devices)).await??)
}

/// `value` as a typed body with `status`, setting `cookie` when given.
fn typed<T: serde::Serialize>(status: u16, value: T, cookie: Option<String>) -> Result<Response> {
    let mut r = (StatusCode::from_u16(status)?, Json(value)).into_response();
    if let Some(c) = cookie {
        r.headers_mut()
            .insert("set-cookie", HeaderValue::try_from(c)?);
    }
    Ok(r)
}

async fn pair(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(c): Json<PairCode>,
) -> Result<Response> {
    let code = digits(&[&c.code]);
    let (pairing, h) = (std::sync::Arc::clone(&app.pairing), headers.clone());
    let tried = store(&app, move |d| pairing.try_code(d, &facts(&h), &code, now())).await?;
    match tried {
        Tried::Paired(token) => {
            let cookie = facts(&headers).cookie(&token);
            typed(200, PairOutcome::Paired, Some(cookie))
        }
        Tried::Expired => typed(410, PairOutcome::Expired, None),
        Tried::Wrong { left } => typed(403, PairOutcome::Wrong { left }, None),
        Tried::Limited { wait } => typed(429, PairOutcome::Limited { wait }, None),
    }
}

async fn pair_request(State(app): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let (agent, who, at) = (facts(&headers).agent(), facts(&headers).client(), now());
    let device = label(&agent);
    let busy = |wait| {
        plain(
            429,
            &format!("Too many devices are asking to pair: try again in {wait}s."),
        )
    };
    if let Err(wait) = app.pairing.may_ask(&who, at) {
        let why = format!("This device asked to pair too often: try again in {wait}s.");
        return plain(429, &why);
    }
    let asked = store(&app, move |d| d.ask(&agent, at)).await;
    if !matches!(asked, Ok(Ok(_))) {
        app.pairing.unask(&who, at);
    }
    let (word, claim) = match asked? {
        Ok(asked) => asked,
        Err(wait) => return busy(wait),
    };
    app.hub.push().send(&Note {
        title: "Pair a new device?".to_owned(),
        body: format!("{device} · check word {word}"),
        tag: "pair".to_owned(),
        url: "/".to_owned(),
        item: 0,
        category: Category::Open,
        level: Level::Active,
    });
    Ok(Json(PairAsked { word, claim }).into_response())
}

async fn pair_claim(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(c): Json<ClaimRef>,
) -> Result<Response> {
    match store(&app, move |d| d.collect(&c.claim, now())).await? {
        Claim::Paired(token) => {
            let cookie = facts(&headers).cookie(&token);
            typed(200, ClaimState::Paired, Some(cookie))
        }
        Claim::Waiting => typed(202, ClaimState::Waiting, None),
        Claim::Declined(by) => typed(403, ClaimState::Declined { by }, None),
        Claim::Gone => typed(410, ClaimState::Gone, None),
    }
}

async fn pair_cancel(State(app): State<AppState>, Json(c): Json<ClaimRef>) -> Result<Json<Said>> {
    store(&app, move |d| d.cancel(&c.claim)).await?;
    Ok(Json(Said::new("cancelled")))
}

async fn pair_asks(State(app): State<AppState>, _: Paired) -> Result<Json<Vec<Asking>>> {
    Ok(Json(store(&app, |d| d.asking(now())).await?))
}

async fn pair_answer(
    State(app): State<AppState>,
    headers: HeaderMap,
    me: Paired,
    Json(a): Json<PairAnswer>,
) -> Result<Response> {
    if a.yes {
        let Some(p) = a.passkey.as_ref() else {
            return plain(400, "Approving needs a passkey.");
        };
        if let Err(why) = app
            .pairing
            .assert(&app.devices(), &facts(&headers), p, now())?
        {
            return plain(403, why);
        }
    }
    let (by, yes) = (me.0.label.clone(), a.yes);
    if store(&app, move |d| d.answer(&a.id, a.yes, &by, now())).await? {
        Ok(Json(Said::new(if yes { "approved" } else { "declined" })).into_response())
    } else {
        plain(410, "That request ran out or was answered already.")
    }
}

async fn devices_pair(
    State(app): State<AppState>,
    headers: HeaderMap,
    _: Paired,
) -> Result<Json<Code>> {
    Ok(Json(open_code(&app.devices(), &facts(&headers), now())?))
}

async fn passkey_challenge(
    State(app): State<AppState>,
    me: Option<Paired>,
) -> Result<Json<Challenge>> {
    let challenge = if me.is_some() {
        app.pairing.owned_challenge(now())?
    } else {
        app.pairing.challenge(now())?
    };
    let keys = store(&app, Devices::passkeys).await?;
    let ids = keys.into_iter().map(|k| k.id).collect();
    Ok(Json(Challenge { challenge, ids }))
}

async fn passkey_add(
    State(app): State<AppState>,
    headers: HeaderMap,
    me: Paired,
    Json(p): Json<NewPasskey>,
) -> Result<Response> {
    let devices = app.devices();
    match app
        .pairing
        .register(&devices, (&facts(&headers), &me.0), p, now())?
    {
        Ok(()) => Ok(Json(Said::new("passkey saved")).into_response()),
        Err(why) => plain(400, why),
    }
}

async fn passkey_list(State(app): State<AppState>, me: Paired) -> Result<Json<Vec<PasskeyRow>>> {
    let me = me.0.id;
    let keys = store(&app, Devices::passkeys).await?;
    let rows = keys.into_iter().map(|k| PasskeyRow {
        mine: k.device == me,
        id: k.id,
        label: k.label,
        created: k.created,
        used: k.used,
    });
    Ok(Json(rows.collect()))
}

async fn passkey_remove(
    State(app): State<AppState>,
    Json(p): Json<PasskeyRef>,
) -> Result<Response> {
    if store(&app, move |d| d.remove_passkey(&p.id)).await? {
        Ok(Json(Said::new("passkey removed")).into_response())
    } else {
        Err(ApiError::said(StatusCode::NOT_FOUND, "No such passkey."))
    }
}

async fn passkey_signin(
    State(app): State<AppState>,
    headers: HeaderMap,
    Json(a): Json<Assertion>,
) -> Result<Response> {
    let devices = app.devices();
    match app.pairing.sign_in(&devices, &facts(&headers), &a, now())? {
        Ok(token) => {
            let cookie = facts(&headers).cookie(&token);
            typed(200, Said::new("signed in"), Some(cookie))
        }
        Err(why) => plain(403, why),
    }
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/pair", post(pair))
        .route("/pair/request", post(pair_request))
        .route("/pair/claim", post(pair_claim))
        .route("/pair/cancel", post(pair_cancel))
        .route("/pair/asks", get(pair_asks))
        .route("/pair/answer", post(pair_answer))
        .route("/devices/pair", post(devices_pair))
        .route("/passkey/challenge", post(passkey_challenge))
        .route("/passkeys", post(passkey_add).merge(get(passkey_list)))
        .route("/passkeys/remove", post(passkey_remove))
        .route("/passkey/signin", post(passkey_signin))
}
