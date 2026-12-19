use std::{fs, time::UNIX_EPOCH};

use cooee_core::Config;

use crate::cli::{Failed, Flag, Invocation};

pub(super) const USAGE: &str = "perf [--minutes <n>] [--budget | --screens] | perf --store";
pub(super) const FLAGS: &[Flag] = &[
    Flag::Value("--minutes"),
    Flag::Switch("--store"),
    Flag::Switch("--budget"),
    Flag::Switch("--screens"),
];

pub(super) fn run(inv: &Invocation) -> Result<(), Failed> {
    if !inv.rest().is_empty() {
        return Err(Failed::Usage);
    }
    if inv.on("--store") {
        return Ok(store()?);
    }
    let Ok(minutes) = inv.value("--minutes").map_or(Ok(60), str::parse::<u64>) else {
        return Err(Failed::Usage);
    };
    let (budget, screens) = (inv.on("--budget"), inv.on("--screens"));
    Ok(perf(&inv.config()?, minutes, budget, screens)?)
}

fn perf(config: &Config, minutes: u64, budget: bool, screens: bool) -> Result<(), String> {
    let data = config
        .data_dir()
        .ok_or("no data folder: set `data` or HOME")?;
    let text = match fs::read_to_string(data.join(cooee_core::perf::FILE)) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let now = cooee_core::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    let since = now.saturating_sub(minutes.saturating_mul(60_000));
    if screens {
        cooee_core::say_open!("{}", cooee_core::perf::screens(&text, since));
        return Ok(());
    }
    cooee_core::say_open!("{}", cooee_core::perf::table(&text, since));
    let over = if budget {
        cooee_core::perf::over_budget(&text, since)
    } else {
        Vec::new()
    };
    if !over.is_empty() {
        return Err(format!("over budget: {}", over.join(", ")));
    }
    Ok(())
}

fn store() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("cooee-perf-store-{}", std::process::id()));
    let rows = cooee_core::perf::store(&dir);
    fs::remove_dir_all(&dir).ok();
    cooee_core::say_open!("{}", cooee_core::perf::store_table(&rows?));
    Ok(())
}
