//! `cooee serve`: opens the hub, its routines and sign-ins, and serves the typed API under [`API`] behind the gate
//! until Ctrl+C or `SIGTERM` (a request in flight gets [`DRAIN`] to finish).

use std::{
    io,
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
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

use crate::{
    Hub,
    gate::{self, API, Gate},
    http::{ApiError, AppState},
    hub::{self, Seed},
    net::Curl,
    recipe::{Data, profiles, recipe},
    routes,
};

const BODY: usize = 2 << 20;

const DRAIN: Duration = Duration::from_secs(30);

fn starter(logins: Arc<Logins>, data: Arc<Data>) -> hub::Starter {
    Box::new(move |hub, persona| {
        let (data, config) = (&data.0, data.1.as_deref());
        let list = profiles((data, config));
        let empty = (String::new(), String::new());
        let registry = hub.mcp()?;
        let ask = ("", None, persona);
        recipe(
            &logins,
            (data, config, &list, &registry),
            ask,
            PathBuf::default(),
            (empty, false),
        )
    })
}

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
pub fn router(served: Served, data: &Path, bind: IpAddr) -> Router {
    let Served {
        hub,
        runner,
        logins,
        config,
    } = served;
    let data = Arc::new(Data(data.to_owned(), config.dir.clone()));
    hub.set_starter(starter(Arc::clone(&logins), Arc::clone(&data)));
    let gate = Arc::new(Gate {
        names: names(bind, &config.allowed_hosts),
        devices: Devices::new(&data.0),
    });
    let state = AppState {
        connectors: Arc::new(Connectors::new(&data.0, KEYCHAIN, Arc::new(Curl))),
        pairing: Arc::new(Pairing::default()),
        started: crate::now(),
        hub,
        runner,
        logins,
        config,
        data,
    };
    Router::new()
        .nest(API, routes::routes())
        .fallback(async || ApiError::not_found())
        .layer(DefaultBodyLimit::max(BODY))
        .layer(from_fn_with_state(gate, gate::gate))
        .layer(from_fn(gate::validators))
        .layer(from_fn(gate::gzip))
        .layer(from_fn(gate::timing))
        .with_state(state)
}

/// Opens the threads (`config`'s data folder and shed) and serves the API on `bind:port` until Ctrl+C or
/// `SIGTERM`; `ready` gets the bound address once it listens.
pub fn serve(config: &Config, ready: impl FnOnce(SocketAddr)) -> io::Result<()> {
    reachable(config)?;
    let data = config
        .data_dir()
        .ok_or_else(|| io::Error::other("no data folder: set `data` or HOME"))?;
    crate::crash::catch(&data);
    housekeep(config, &data);
    cooee_core::perf::init(&data, config.perf.slow_ms)?;
    let shed = cooee_core::Shed::new(config.shed_dir.as_deref());
    let providers = cooee_core::Providers::load(config.providers.as_deref(), &shed);
    let logins = Logins::new(shed.clone(), providers.clone(), &data);
    let listener = std::net::TcpListener::bind((config.bind, config.port))?;
    listener.set_nonblocking(true)?;
    let opened = Seed {
        shed,
        providers,
        data: &data,
        config,
    };
    let hub = Hub::open(opened).map_err(io::Error::other)?;
    retain(config, data.clone());
    probe_daily(Arc::clone(&hub), Arc::clone(&logins));
    let dirs = (config.dir.as_deref(), data.as_path());
    let runner = Arc::new(Runner::new(Arc::clone(&hub), dirs, config.hooks.clone()));
    let served = Served {
        hub: Arc::clone(&hub),
        runner: Arc::clone(&runner),
        logins,
        config: Arc::new(config.clone()),
    };
    let router = router(served, &data, config.bind);
    let hooks = config.hooks.as_ref().map(|h| h.bind);
    run(listener, (hub, runner, hooks), router, ready)
}

fn retain(config: &Config, kept: std::path::PathBuf) {
    let history = config.history;
    std::thread::spawn(move || {
        loop {
            match cooee_core::Store::open(&kept).and_then(|s| s.retain(hub::now(), &history)) {
                Ok(r) if r == cooee_core::storage::Retained::default() => {}
                Ok(r) => cooee_core::note!(
                    "cooee: history: archived or trimmed {} items, deleted {} archive months and {} files",
                    r.items,
                    r.archives,
                    r.files
                ),
                Err(e) => cooee_core::note!("cooee: history: {e}"),
            }
            cooee_core::clock::sleep(Duration::from_hours(1));
        }
    });
}

fn housekeep(config: &Config, data: &Path) {
    let logs = (config.logs.clone(), data.to_owned());
    std::thread::spawn(move || {
        loop {
            for name in cooee_core::logs::FILES {
                if let Err(e) = logs.0.rotate(&logs.1.join(name)) {
                    cooee_core::note!("cooee: rotating {name}: {e}");
                }
            }
            cooee_core::clock::sleep(Duration::from_secs(600));
        }
    });
}

fn reachable(config: &Config) -> io::Result<()> {
    if !config.bind.is_loopback() && config.allowed_hosts.is_empty() {
        return Err(io::Error::other(format!(
            "listening on {} needs `allowed_hosts` (the names the phone uses, e.g. the Tailscale name)",
            config.bind
        )));
    }
    let own = config.path.is_some() && config.path == Config::default_path(&config.instance);
    if let Some(dir) = config.dir.as_deref().filter(|d| own && d.is_dir()) {
        cooee_core::gitignore::write(dir)?;
    }
    Ok(())
}

fn probe_daily(daily: Arc<Hub>, signins: Arc<Logins>) {
    std::thread::spawn(move || {
        loop {
            for (agent, account) in daily.stale(hub::now()) {
                let (_, launch) = signins.home(&agent, Some(&account));
                if let Err(e) = daily.probe(&agent, &account, &launch) {
                    cooee_core::note!("cooee: models of {agent}: {e}");
                }
            }
            cooee_core::clock::sleep(Duration::from_hours(1));
        }
    });
}

fn run(
    listener: std::net::TcpListener,
    (hub, runner, hooks): (Arc<Hub>, Arc<Runner<Hub>>, Option<SocketAddr>),
    router: Router,
    ready: impl FnOnce(SocketAddr),
) -> io::Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let listener = tokio::net::TcpListener::from_std(listener)?;
            let addr = listener.local_addr()?;
            hub.listening(format!("http://127.0.0.1:{}{API}", addr.port()));
            if let Some(bind) = hooks {
                crate::hooks::listen(&runner, bind)?;
            }
            Runner::every(&runner, Duration::from_secs(30));
            ready(addr);
            served(listener, router).await
        })
}

/// Serves `router` on `listener` until Ctrl+C or `SIGTERM`, then drains for at most [`DRAIN`].
pub(crate) async fn served(listener: tokio::net::TcpListener, router: Router) -> io::Result<()> {
    let stop = Arc::new(tokio::sync::Notify::new());
    let told = Arc::clone(&stop);
    let app = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown().await;
        told.notify_one();
    });
    let drained = async {
        stop.notified().await;
        tokio::time::sleep(DRAIN).await;
    };
    tokio::select! {
        done = server => done,
        () = drained => Ok(()),
    }
}

async fn shutdown() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            cooee_core::note!("cooee: Ctrl+C: {e}");
            std::future::pending::<()>().await;
        }
    };
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut term) => {
                term.recv().await;
            }
            Err(e) => {
                cooee_core::note!("cooee: SIGTERM: {e}");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}
