//! `cooee serve`: opens the hub, its routines and sign-ins, and serves the typed API under [`API`] behind the gate
//! until Ctrl+C or `SIGTERM` (a request in flight gets [`DRAIN`] to finish).

use std::{
    io,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use axum::Router;
use cooee_core::{Config, logins::Logins, routines::runtime::Runner};
use cooee_http::{API, Served, crash, hooks, router};
use cooee_hub::{Hub, Seed, now};

use crate::stop::Until;

const DRAIN: Duration = Duration::from_secs(30);

/// Opens the threads (`config`'s data folder and shed) and serves the API on `bind:port` until Ctrl+C or
/// `SIGTERM`; `ready` gets the bound address once it listens.
pub fn serve(config: &Config, ready: impl FnOnce(SocketAddr)) -> io::Result<()> {
    reachable(config)?;
    let data = config
        .data_dir()
        .ok_or_else(|| io::Error::other("no data folder: set `data` or HOME"))?;
    crash::catch_for(config, &data);
    cooee_core::perf::init(&data, config.perf.slow_ms)?;
    let crashes = config.state_dir().map_or_else(
        || data.join(crash::JSONL_FILE),
        |s| s.join(crash::JSONL_FILE),
    );
    serve_with(config, (&data, crashes), Until::Signal, ready).inspect_err(|e| {
        crash::record_fatal("cooee-server:serve", &e.to_string(), None);
    })
}

pub(crate) fn serve_with(
    config: &Config,
    (data, crashes): (&Path, PathBuf),
    until: Until,
    ready: impl FnOnce(SocketAddr),
) -> io::Result<()> {
    housekeep(config, data);
    let shed = cooee_core::Shed::new(config.shed_dir.as_deref());
    let providers = cooee_core::Providers::load(config.providers.as_deref(), &shed);
    let logins = Logins::new(shed.clone(), providers.clone(), data);
    let listener = std::net::TcpListener::bind((config.bind, config.port))?;
    listener.set_nonblocking(true)?;
    let opened = Seed {
        shed,
        providers,
        data,
        config,
    };
    let hub = Hub::open(opened).map_err(io::Error::other)?;
    retain(config, data.to_owned());
    hub.probe_daily(&logins);
    let dirs = (config.dir.as_deref(), data);
    let runner = Arc::new(Runner::new(Arc::clone(&hub), dirs, config.hooks.clone()));
    let served = Served {
        hub: Arc::clone(&hub),
        runner: Arc::clone(&runner),
        logins,
        config: Arc::new(config.clone()),
    };
    let router = router(served, data, config.bind, crashes);
    let hooks = config.hooks.as_ref().map(|h| h.bind);
    run(listener, (hub, runner, hooks), (router, until), ready)
}

fn retain(config: &Config, kept: std::path::PathBuf) {
    let history = config.history;
    std::thread::spawn(move || {
        loop {
            match cooee_core::Store::open(&kept).and_then(|s| s.retain(now(), &history)) {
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

pub(crate) fn reachable(config: &Config) -> io::Result<()> {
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

fn run(
    listener: std::net::TcpListener,
    (hub, runner, hooks): (Arc<Hub>, Arc<Runner<Hub>>, Option<SocketAddr>),
    (router, until): (Router, Until),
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
                listen(&runner, bind, until.clone())?;
            }
            Runner::every(&runner, Duration::from_secs(30));
            ready(addr);
            served(listener, router, until).await
        })
}

/// Serves the hooks on `bind` (on the running tokio runtime) until the server stops (`until`).
fn listen(runner: &Arc<Runner<Hub>>, bind: SocketAddr, until: Until) -> io::Result<()> {
    let listener = std::net::TcpListener::bind(bind)?;
    listener.set_nonblocking(true)?;
    let listener = tokio::net::TcpListener::from_std(listener)?;
    tokio::spawn(served(listener, hooks::router(Arc::clone(runner)), until));
    Ok(())
}

/// Serves `router` on `listener` until `until`, then drains for at most [`DRAIN`].
async fn served(listener: tokio::net::TcpListener, router: Router, until: Until) -> io::Result<()> {
    let stop = Arc::new(tokio::sync::Notify::new());
    let told = Arc::clone(&stop);
    let app = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        until.reached().await;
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
