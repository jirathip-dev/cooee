use std::{
    collections::BTreeMap,
    env,
    fs::{self, OpenOptions},
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use cooee_core::Config;
use serde::Deserialize;

use crate::{
    devices::now,
    service::{label, service},
    setup,
};

/// The commit this binary was built at: `COOEE_REV`, set by the release workflow.
pub const REV: Option<&str> = option_env!("COOEE_REV");

const VERSION: &str = env!("CARGO_PKG_VERSION");

const FEED: &str = "https://github.com/jirathip-dev/cooee/releases/latest/download/feed.json";

const KEY: Option<&str> = option_env!("COOEE_UPDATE_KEY");

#[derive(Deserialize)]
struct Feed {
    releases: Vec<Release>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
    channel: String,
    #[serde(default)]
    assets: BTreeMap<String, Asset>,
}

#[derive(Deserialize, Clone)]
struct Asset {
    url: String,
    sha256: String,
    signature: Option<String>,
}

fn asset() -> String {
    let os = if cfg!(target_os = "macos") {
        "apple-darwin"
    } else {
        "unknown-linux-gnu"
    };
    format!("cooee-{}-{os}", env::consts::ARCH)
}

fn source(config: &Config) -> &str {
    config.update_feed.as_deref().unwrap_or(FEED)
}

fn remote(src: &str) -> bool {
    src.contains("://")
}

fn read(src: &str) -> Result<String, String> {
    let got = if remote(src) {
        setup::output(&["curl", "-sfL", "--max-time", "20", src])
    } else {
        fs::read_to_string(src).ok()
    };
    got.ok_or(format!("{src}: no answer"))
}

fn download(from: &str, to: &Path) -> bool {
    if remote(from) {
        let to = to.display().to_string();
        setup::ok(&["curl", "-sfL", "--max-time", "300", "-o", &to, from])
    } else {
        fs::copy(from, to).is_ok()
    }
}

fn locate(src: &str, url: &str) -> String {
    if remote(url) || url.starts_with('/') {
        return url.to_owned();
    }
    src.rsplit_once('/')
        .map_or(url.to_owned(), |(base, _)| format!("{base}/{url}"))
}

fn tagged(version: &str) -> Option<Vec<u64>> {
    version
        .strip_prefix('v')
        .unwrap_or(version)
        .split('.')
        .map(|p| p.parse().ok())
        .collect()
}

fn latest(config: &Config) -> Result<Release, String> {
    let src = source(config);
    let feed: Feed = serde_json::from_str(&read(src)?).map_err(|e| format!("{src}: {e}"))?;
    let channel = &config.update_channel;
    feed.releases
        .into_iter()
        .filter(|r| &r.channel == channel)
        .filter_map(|r| Some((tagged(&r.version)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
        .ok_or(format!("{src}: no tagged release on {channel}"))
}

/// Whether to install the feed's `latest` version: not when this `installed` one is as new, or it failed to install before under it.
pub fn decide(installed: &str, failed: Option<&str>, latest: &str) -> Result<(), String> {
    if tagged(latest) <= tagged(installed) {
        Err(format!("up to date at {installed}"))
    } else if failed == Some(mark(installed, latest).as_str()) {
        Err(format!(
            "{latest} failed to install before: it waits for a newer one"
        ))
    } else {
        Ok(())
    }
}

/// Whether `auto_update = false` holds this run back: only a scheduled one (no terminal), never `--check` nor a
/// `cooee update` typed at a terminal.
fn held(auto_update: bool, check: bool, typed: bool) -> bool {
    !auto_update && !check && !typed
}

fn mark(installed: &str, version: &str) -> String {
    format!("{version} by {installed}")
}

/// `cooee --version`: the version and the commit it was built at, if known.
pub fn version() -> ExitCode {
    let rev = REV.map_or_default(|r| format!(" ({r})"));
    cooee_core::say!("cooee {VERSION}{rev}");
    ExitCode::SUCCESS
}

/// `cooee update --check`: what [`run`] would do; nothing changes.
pub fn check(config: &Config) -> Result<(), String> {
    update(config, true)
}

/// `cooee update`: installs the feed's newest release on its channel if [`decide`] says so.
pub fn run(config: &Config) -> Result<(), String> {
    update(config, false)
}

fn update(config: &Config, check: bool) -> Result<(), String> {
    let data = config.data_dir().ok_or("no data folder")?;
    if held(config.auto_update, check, std::io::stdin().is_terminal()) {
        cooee_core::say!("auto-update is off (auto_update = false in the config)");
        return Ok(());
    }
    let failed = fs::read_to_string(data.join("update.failed")).ok();
    let release = latest(config)?;
    let version = &release.version;
    let found = decide(VERSION, failed.as_deref(), version).and_then(|()| {
        release
            .assets
            .get(&asset())
            .cloned()
            .ok_or(format!("{version} has no {}, not installed", asset()))
    });
    let found = match found {
        Ok(found) => found,
        Err(why) if !check => {
            log(&data, &why)?;
            return chief(config, &data);
        }
        Err(why) => {
            cooee_core::say!("would do nothing: {why}");
            return Ok(());
        }
    };
    let job = label(&config.instance);
    if check {
        cooee_core::say!(
            "would install {version} from {}, restart {job} and check that port {} answers",
            source(config),
            config.port
        );
        return Ok(());
    }
    match install(config, &bin()?, version, &found) {
        Ok(()) => {
            log(&data, &format!("installed {version}"))?;
            chief(config, &data)
        }
        Err(fault) => handle_install_fault(config, &data, version, fault),
    }
}

fn handle_install_fault(
    config: &Config,
    data: &Path,
    version: &str,
    fault: Fault,
) -> Result<(), String> {
    let why = match fault {
        Fault::Release(why) => {
            fs::write(data.join("update.failed"), mark(VERSION, version))
                .map_err(|e| e.to_string())?;
            why
        }
        Fault::Local(why) => why,
    };
    let note = cooee_server::Note {
        title: "cooee update".to_owned(),
        body: why.chars().take(120).collect(),
        tag: "update".to_owned(),
        url: "/".to_owned(),
        item: 0,
        category: cooee_server::Category::Open,
        level: cooee_server::Level::Active,
    };
    let push = cooee_server::Push::new(data).with_apns(config.apns.clone());
    log(data, &why)?;
    push.send_now(None, &note);
    Err(why)
}

fn chief(config: &Config, data: &Path) -> Result<(), String> {
    setup::Setup::ensure_chief(config).map_or(Ok(()), |line| log(data, &line))
}

fn bin() -> Result<PathBuf, String> {
    let home = cooee_core::env_var("HOME").ok_or("no HOME")?;
    Ok(Path::new(&home).join(".local/bin/cooee"))
}

fn install(config: &Config, bin: &Path, version: &str, found: &Asset) -> Result<(), Fault> {
    let new = bin.with_extension("new");
    let not = |why: String| format!("{version} not installed: {why}");
    let old = bin.with_extension("old");
    let swapped = fetch(config, &new, version, found).and_then(|()| {
        let shown = bin.display();
        fs::copy(bin, &old)
            .map_err(|e| format!("keeping {shown}: {e}"))
            .and_then(|_| fs::rename(&new, bin).map_err(|e| format!("swapping {shown}: {e}")))
            .map_err(Fault::Local)
    });
    if let Err(fault) = swapped {
        fs::remove_file(&new).ok();
        return Err(match fault {
            Fault::Release(why) => Fault::Release(not(why)),
            Fault::Local(why) => Fault::Local(not(why)),
        });
    }
    if restart(config) {
        return Ok(());
    }
    let why = format!("the service doesn't answer on port {}", config.port);
    if let Err(e) = fs::rename(&old, bin) {
        let shown = bin.display();
        return Err(Fault::Release(not(format!(
            "{why}; putting back {shown}: {e}"
        ))));
    }
    let back = if restart(config) {
        "it serves again"
    } else {
        "it doesn't answer either"
    };
    Err(Fault::Release(not(format!(
        "{why}; rolled back to the old binary: {back}"
    ))))
}

/// The health check's call: `/api/v1/health`, open to an unpaired caller, failing (`-f`) on any error status so a
/// build that answers 500 is rolled back.
fn probe(port: u16) -> [String; 7] {
    let url = format!("http://127.0.0.1:{port}/api/v1/health");
    ["curl", "-sf", "-o", "/dev/null", "--max-time", "2", &url].map(str::to_owned)
}

fn restart(config: &Config) -> bool {
    let probe = probe(config.port);
    let probe: Vec<&str> = probe.iter().map(String::as_str).collect();
    service(config, None, "serve").is_ok_and(|s| s.restart().is_ok())
        && setup::wait(|| setup::ok(&probe))
}

fn log(data: &Path, line: &str) -> Result<(), String> {
    if std::io::stdout().is_terminal() {
        cooee_core::say!("{line}");
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(data.join("update.log"));
    file.and_then(|mut f| writeln!(f, "{} {line}", now() / 1000))
        .map_err(|e| e.to_string())
}

/// `cooee doctor`'s line: the installed version, the feed's latest on its channel, the last check and whether auto-update is on.
pub fn doctor(config: &Config) {
    let latest = latest(config).map(|r| format!("{} on {}", r.version, config.update_channel));
    let log = config.data_dir().map(|d| d.join("update.log"));
    let ago = log.and_then(|l| fs::metadata(l).ok()?.modified().ok()?.elapsed().ok());
    cooee_core::say!(
        "info update: installed {VERSION}, latest {} from {}, last check {}, auto-update {}",
        latest.unwrap_or_else(|e| e),
        source(config),
        ago.map_or("never".to_owned(), |a| format!(
            "{} min ago",
            a.as_secs() / 60
        )),
        if config.auto_update { "on" } else { "off" }
    );
}

mod fetch;
#[cfg(test)]
mod tests;

use fetch::{Fault, fetch};
