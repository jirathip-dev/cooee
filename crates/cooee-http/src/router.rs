//! The whole API as one router: the routes under [`API`], behind the gate.

use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware::{from_fn, from_fn_with_state},
};
use cooee_core::{
    Config, Devices,
    connectors::{Connectors, KEYCHAIN},
    logins::Logins,
    pairing::{Pairing, names},
    routines::runtime::Runner,
};
use cooee_push::net::Curl;

use crate::{
    Hub,
    gate::{self, API, Gate},
    hooks,
    http::{ApiError, AppState},
    recipe::Data,
    routes,
    routing::{get, post},
};

const BODY: usize = 2 << 20;

/// What [`router`] serves: the hub and its routines, the sign-ins, the config and the data and config folders.
pub struct Served {
    /// The threads.
    pub hub: Arc<Hub>,
    /// Their routines.
    pub runner: Arc<Runner<Hub>>,
    /// The providers' sign-ins.
    pub logins: Arc<Logins>,
    /// The whole config.
    pub config: Arc<Config>,
}

/// The typed API over `served`, nested under [`API`], behind the gate: requests must name `bind`, localhost or
/// one of the config's `allowed_hosts`; devices are paired in the data folder.
/// `/status` reports the last crash in `crashes`.
pub fn router(served: Served, data: &Path, bind: IpAddr, crashes: PathBuf) -> Router {
    let Served {
        hub,
        runner,
        logins,
        config,
    } = served;
    let data = Arc::new(Data(data.to_owned(), config.dir.clone()));
    hub.launch_with(Arc::clone(&logins));
    let gate = Arc::new(Gate {
        names: names(bind, &config.allowed_hosts),
        devices: Devices::new(&data.0),
    });
    let state = AppState {
        connectors: Arc::new(Connectors::new(&data.0, KEYCHAIN, Arc::new(Curl))),
        pairing: Arc::new(Pairing::default()),
        started: crate::now(),
        crashes,
        hub,
        runner,
        logins,
        config,
        data,
    };
    Router::new()
        .route("/status", get(routes::status::status))
        .route("/hooks/alerts", post(hooks::alerts))
        .nest(API, routes::routes())
        .fallback(async || ApiError::not_found())
        .layer(DefaultBodyLimit::max(BODY))
        .layer(from_fn_with_state(gate, gate::gate))
        .layer(from_fn(gate::validators))
        .layer(from_fn(gate::gzip))
        .layer(from_fn(gate::timing))
        .with_state(state)
}
