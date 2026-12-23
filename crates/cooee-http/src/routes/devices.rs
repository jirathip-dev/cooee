//! The paired devices (`GET /devices`, `/devices/remove`, `/devices/rename`) and what an unpaired device's pair
//! sheet reads (`GET /pair`: the host, whether it is paired, its open request).

use axum::{
    Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
};
use cooee_core::{
    api::{DeviceRef, DeviceRename, DeviceRow, PairInfo, PairRequest, Said},
    pairing::{COOKIE, rp_id},
};
use serde::Deserialize;

use super::settings_io::on_devices;
use crate::{
    http::{ApiError, AppState, Json, Paired, Result, facts, now},
    routing::{get, post},
};

async fn device_list(State(app): State<AppState>, me: Paired) -> Result<Json<Vec<DeviceRow>>> {
    let me = me.0.id;
    let list = on_devices(&app, cooee_core::Devices::list).await?;
    let rows = list.into_iter().map(|d| DeviceRow {
        me: d.id == me,
        id: d.id,
        label: d.label,
        created: d.created,
        used: d.used,
        by: d.by,
    });
    Ok(Json(rows.collect()))
}

async fn device_remove(
    State(app): State<AppState>,
    _: Paired,
    Json(d): Json<DeviceRef>,
) -> Result<Json<Said>> {
    let id = d.id.clone();
    if on_devices(&app, move |all| all.remove(&id)).await? {
        app.pairing.lock_terminal(&d.id);
        Ok(Json(Said::new(format!("removed {}", d.id))))
    } else {
        let why = format!("No device {}.", d.id);
        Err(ApiError::said(StatusCode::NOT_FOUND, why))
    }
}

async fn device_rename(
    State(app): State<AppState>,
    _: Paired,
    Json(r): Json<DeviceRename>,
) -> Result<Json<Said>> {
    let label: String = r.label.trim().chars().take(40).collect();
    if label.is_empty() {
        return Err(ApiError::said(StatusCode::BAD_REQUEST, "Give it a name."));
    }
    let to = label.clone();
    if on_devices(&app, move |d| d.rename(&r.id, &to)).await? {
        Ok(Json(Said::new(label)))
    } else {
        let why = "That device isn't paired any more.";
        Err(ApiError::said(StatusCode::NOT_FOUND, why))
    }
}

#[derive(Deserialize)]
struct ClaimQuery {
    claim: Option<String>,
}

/// `GET /pair` is an open call, so the gate attaches no device: read the cookie here.
async fn pair_info(
    State(app): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ClaimQuery>,
) -> Result<Json<PairInfo>> {
    let h = facts(&headers);
    let host = rp_id(h.host()).to_owned();
    let token = h.jar(COOKIE).map(str::to_owned);
    let claim = q.claim.filter(|c| !c.is_empty()).or_else(|| h.claim());
    let (paired, peek) = on_devices(&app, move |d| {
        let paired = match token {
            Some(t) => d.find(&t, now())?.is_some(),
            None => false,
        };
        let peek = match claim {
            Some(c) if !paired => Some(d.peek(&c, now())?),
            _ => None,
        };
        Ok((paired, peek))
    })
    .await?;
    let request = peek.map(PairRequest::from);
    Ok(Json(PairInfo {
        host,
        paired,
        request,
    }))
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/devices", get(device_list))
        .route("/devices/remove", post(device_remove))
        .route("/devices/rename", post(device_rename))
        .route("/pair", get(pair_info))
}
