//! The typed `/api/v1/*` routes: each area's requests and answers are `cooee-core` structs, never screens.

mod chief;
mod connectors;
mod devices;
mod events;
mod folders;
mod logins;
mod mcp;
mod on;
mod pairing;
mod panel;
mod personas;
mod push;
mod relaunch;
mod rooms;
mod routines;
mod rules;
mod secrets;
mod settings_io;
mod skills;
mod speech;
pub(crate) mod status;
mod storage;
mod terminals;
mod threads;

use axum::Router;

use crate::http::AppState;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .merge(devices::routes())
        .merge(logins::routes())
        .merge(connectors::routes())
        .merge(mcp::routes())
        .merge(chief::routes())
        .merge(events::routes())
        .merge(folders::routes())
        .merge(pairing::routes())
        .merge(push::routes())
        .merge(rules::routes())
        .merge(secrets::routes())
        .merge(skills::routes())
        .merge(speech::routes())
        .merge(panel::routes())
        .merge(personas::routes())
        .merge(routines::routes())
        .merge(relaunch::routes())
        .merge(rooms::routes())
        .merge(status::routes())
        .merge(storage::routes())
        .merge(terminals::routes())
        .merge(threads::routes())
}
