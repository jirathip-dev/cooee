use std::{
    io::{BufRead, BufReader},
    net::{Ipv4Addr, SocketAddr, TcpStream},
    process::{Child, Stdio},
    sync::mpsc,
    time::Duration,
};

use cooee_core::{Config, Shed, ShedError, agents_fix, shed_fix};

use crate::service::{BONJOUR, app_items, pairing_url, service, tailnet_name};

pub(crate) fn doctor(config: &Config, fix: bool) -> Result<(), String> {
    let mut failed = Vec::new();
    let mut check = |ok: bool, what: String| {
        cooee_core::say!("{} {what}", if ok { "ok  " } else { "FAIL" });
        if !ok {
            failed.push(format!("FAIL {what}"));
        }
    };
    let service = service(config, None, "serve")?;
    let label = service.label().to_string();
    let loaded = service
        .status()
        .is_ok_and(|s| s.loaded && s.refused.is_none());
    check(
        loaded,
        format!("service {label} loaded (else: cooee install)"),
    );
    let app = app_items();
    if loaded && !app.is_empty() {
        cooee_core::say!(
            "warn both {label} and the Mac app's login items ({}) are installed: two servers on one Mac\n     \
             fix: open the Mac app once (it removes them), or remove them in System Settings > General > Login Items",
            app.join(", ")
        );
    }
    let port = config.port;
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let up = TcpStream::connect_timeout(&addr, Duration::from_secs(2)).is_ok();
    check(up, format!("listening on port {port}"));
    shed_rows(config, &mut check);
    let data = config.data_dir().ok_or("no data folder")?;
    if fix {
        if let Some(line) = crate::setup::Setup::ensure_chief(config) {
            cooee_core::say!("{line}");
        }
    } else if cooee_core::chief::find(config.dir.as_deref(), &data).is_none() {
        cooee_core::say!("warn no Chief\n     fix: cooee doctor --fix");
    }
    push_rows(config, &data);
    crate::update::doctor(config);
    tailnet_rows(config, &mut check);
    if let Some(url) = pairing_url(config) {
        bonjour_row(&url);
    }
    if let Some((up, what)) = hooks(config) {
        check(up, what);
    }
    if failed.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} check(s) failed:\n{}",
            failed.len(),
            failed.join("\n")
        ))
    }
}

fn shed_rows(config: &Config, check: &mut impl FnMut(bool, String)) {
    let shed = Shed::new(config.shed_dir.as_deref());
    match shed.hello() {
        Ok(()) => {
            check(true, format!("shed at {}", shed.socket().display()));
            if shed.installed().is_ok_and(|a| a.is_empty()) {
                cooee_core::say!(
                    "warn no agents installed in shed\n     fix: {}",
                    agents_fix()
                );
            }
        }
        Err(e @ ShedError::Version { .. }) => check(false, format!("shed: {e}")),
        Err(e) => check(false, format!("shed: {e}\n     fix: {}", shed_fix())),
    }
}

fn push_rows(config: &Config, data: &std::path::Path) {
    match cooee_server::Push::new(data)
        .with_apns(config.apns.clone())
        .apns_ready()
    {
        Ok(()) => cooee_core::say!("ok   apns ready"),
        Err(why) => cooee_core::say!("warn apns: {why}: the native app gets no pushes"),
    }
}

fn tailnet_rows(config: &Config, check: &mut impl FnMut(bool, String)) {
    let port = config.port;
    match tailnet_name() {
        None => check(false, "tailnet: no name (is Tailscale up?)".to_owned()),
        Some(name) => {
            let url = format!("https://{name}:{port}/");
            if !config.allowed_hosts.contains(&name) {
                check(false, format!("{url}: add {name:?} to allowed_hosts"));
            }
            let reached = cooee_core::runner::command("curl")
                .args(["-s", "-o", "/dev/null", "--max-time", "5"])
                .arg(format!("{url}pair"))
                .status()
                .is_ok_and(|s| s.success());
            check(
                reached,
                format!(
                    "{url} (else: tailscale serve --bg --https={port} http://127.0.0.1:{port})"
                ),
            );
        }
    }
}

fn bonjour_row(url: &str) {
    let name = cooee_core::runner::local_name();
    let listed = cooee_core::runner::command("dns-sd")
        .args(["-L", &name, BONJOUR, "local"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .is_ok_and(|lookup| {
            let budget = crate::setup::budget(Duration::from_secs(2));
            lists(lookup, format!("url={url} "), budget)
        });
    if listed {
        cooee_core::say!("ok   bonjour {BONJOUR} lists {url}");
    } else {
        cooee_core::say!(
            "warn bonjour: no {BONJOUR} record for {url}: the apps' Nearby will not list this Mac\n     fix: cooee serve advertises it while it runs"
        );
    }
}

/// Whether `lookup` prints `want` within `budget` (it answers as soon as it does); `lookup` is stopped either way.
fn lists(mut lookup: Child, want: String, budget: Duration) -> bool {
    let Some(out) = lookup.stdout.take() else {
        return false;
    };
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let found = BufReader::new(out)
            .lines()
            .map_while(Result::ok)
            .any(|line| line.contains(&want));
        tx.send(found).ok();
    });
    let found = rx.recv_timeout(budget).unwrap_or(false);
    lookup.kill().ok();
    lookup.wait().ok();
    found
}

fn hooks(config: &Config) -> Option<(bool, String)> {
    let h = config.hooks.as_ref()?;
    let up = TcpStream::connect_timeout(&h.bind, Duration::from_secs(2)).is_ok();
    let to = format!("http://{}/hooks", h.bind);
    Some((
        up,
        format!(
            "hooks listening on {} for {}\n     funnel: tailscale funnel --bg --https=8443 --set-path /hooks {to}",
            h.bind, h.url
        ),
    ))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn lookup(script: &str) -> Child {
        Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// A hit answers on its line, not at the budget; a miss answers at the budget and stops the lookup (its
    /// `sleep 30` would otherwise hold the test).
    #[test]
    fn a_listed_record_answers_at_once_and_a_silent_lookup_at_its_budget() {
        let found = lookup("echo 'x url=http://mac:1/ y'; exec sleep 30");
        assert!(lists(
            found,
            "url=http://mac:1/ ".into(),
            Duration::from_secs(20)
        ));

        let silent = lookup("echo 'x url=http://other/ y'; exec sleep 30");
        let budget = Duration::from_millis(50);
        assert!(!lists(silent, "url=http://mac:1/ ".into(), budget));
    }
}
