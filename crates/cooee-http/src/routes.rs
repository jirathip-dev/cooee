mod chief;
pub(crate) mod connectors;
mod devices;
mod events;
mod folders;
mod logins;
mod mcp;
mod notifications;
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
mod threads;

use axum::Router;

use crate::http::AppState;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .merge(chief::routes())
        .merge(connectors::routes())
        .merge(devices::routes())
        .merge(events::routes())
        .merge(folders::routes())
        .merge(logins::routes())
        .merge(mcp::routes())
        .merge(notifications::routes())
        .merge(pairing::routes())
        .merge(panel::routes())
        .merge(personas::routes())
        .merge(push::routes())
        .merge(relaunch::routes())
        .merge(rooms::routes())
        .merge(routines::routes())
        .merge(rules::routes())
        .merge(secrets::routes())
        .merge(skills::routes())
        .merge(speech::routes())
        .merge(status::routes())
        .merge(storage::routes())
        .merge(threads::routes())
}
