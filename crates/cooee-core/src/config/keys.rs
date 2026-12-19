use std::{
    net::{IpAddr, Ipv4Addr},
    path::PathBuf,
};

use serde::Deserialize;

use super::{Apns, Fresh, History, Perf, Retired};

/// cooee's settings, read from `config.toml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// The port `cooee serve` listens on (default 4747; 0 picks a free one).
    pub port: u16,
    /// The address `cooee serve` listens on (default 127.0.0.1); any other needs `allowed_hosts`.
    pub bind: IpAddr,
    /// The names requests may come to besides localhost and `bind` (the Tailscale name), matched exactly.
    pub allowed_hosts: Vec<String>,
    /// The folders a thread may work in: each root and the folders right inside it, nothing outside them (`~/x`: under `$HOME`).
    pub roots: Vec<PathBuf>,
    /// The `shed` binary (default `shed`, found on `PATH`).
    pub shed: PathBuf,
    /// shed's `--dir` (its socket and state); default shed's per-user server.
    pub shed_dir: Option<PathBuf>,
    /// Where threads are stored; default `$XDG_DATA_HOME/cooee/<instance>`, else `~/.local/share/cooee/<instance>`.
    pub data: Option<PathBuf>,
    /// The sign-ins sheet's providers (`[[providers]]`), each row over the provider of its name field by field; default every registered provider with shed's record of its agent (see [`crate::provider::specs`]).
    pub providers: Option<Vec<toml::Table>>,
    /// Retired (#1007): the server's default theme pack; read, logged and ignored.
    pub theme: Retired,
    /// The config file's folder (set by [`Config::load`]).
    #[serde(skip)]
    pub dir: Option<PathBuf>,
    /// The config file itself, where roots added on the phone are saved (set by [`Config::load`]).
    #[serde(skip)]
    pub path: Option<PathBuf>,
    /// Retired (#1080): the `[[plugins]]` entries; read, logged and ignored.
    pub plugins: Retired,
    /// Retired (#1080): the plugin index; read, logged and ignored.
    pub plugin_index: Retired,
    /// The skill index `cooee skill add` and the persona panel list (#496); default the built-in one (`skills/index.toml` in cooee's repo).
    pub skill_index: Option<PathBuf>,
    /// The instance's name (`cooee serve --instance`, default `cooee`): its own config, data folder and pairing.
    #[serde(skip)]
    pub instance: String,
    /// Timing (`[perf]`).
    pub perf: Perf,
    /// Log rotation (`[logs]`).
    pub logs: crate::logs::Logs,
    /// The MCP servers profiles pick from (`[[mcp]]`, #56); #3 types and checks them.
    pub mcp: Vec<toml::Table>,
    /// Retired (#1037): the agent browser's Chromium; read, logged and ignored.
    pub chromium: Retired,
    /// Retired (#1037): the desks' `container` CLI; read, logged and ignored.
    pub container: Retired,
    /// Apple push for the native app (`[apns]`, #130); its key is `<data>/apns.p8`.
    pub apns: Option<Apns>,
    /// GitHub webhooks for routines (`[hooks]`, #261); off when unset; #3 types and checks them.
    pub hooks: Option<toml::Table>,
    /// Whether `cooee update` (its timer, every 15 minutes) installs the feed's newest release (default on, #332); off for packagers.
    pub auto_update: bool,
    /// The release feed `cooee update` reads, a URL or a path (#1215); default the public releases feed.
    pub update_feed: Option<String>,
    /// The feed channel `cooee update` follows (default `stable`); pin another to stay on it.
    pub update_channel: String,
    /// The base64 P-256 public key a release must be signed by; default the one the build was made with.
    pub update_key: Option<String>,
    /// How many minutes an approval a routine's run raised waits before it counts as Deny (default 30, #505).
    pub approval_expiry_minutes: u64,
    /// How long thread items stay in the hot store in full (`[history]`, #364).
    pub history: History,
    /// When a persona's chat starts a fresh session (`[fresh]`, #1270).
    pub fresh: Fresh,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 4747,
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            allowed_hosts: Vec::new(),
            roots: Vec::new(),
            shed: PathBuf::from("shed"),
            shed_dir: None,
            data: None,
            providers: None,
            plugins: Retired::default(),
            plugin_index: Retired::default(),
            skill_index: None,
            theme: Retired::default(),
            dir: None,
            path: None,
            instance: "cooee".to_owned(),
            perf: Perf::default(),
            logs: crate::logs::Logs::default(),
            mcp: Vec::new(),
            chromium: Retired::default(),
            container: Retired::default(),
            apns: None,
            hooks: None,
            auto_update: true,
            update_feed: None,
            update_channel: "stable".to_owned(),
            update_key: None,
            approval_expiry_minutes: 30,
            history: History::default(),
            fresh: Fresh::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_from_toml_unknown_key_rejected() {
        assert_eq!(
            toml::from_str::<Config>("port = 8080").unwrap(),
            Config {
                port: 8080,
                ..Config::default()
            }
        );
        assert_eq!(toml::from_str::<Config>("").unwrap(), Config::default());
        let e = toml::from_str::<Config>("prot = 8080")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("unknown field `prot`") && e.contains("port"),
            "{e}"
        );
    }

    #[test]
    fn the_retired_browser_desk_theme_and_plugin_keys_still_load() {
        let old = "port = 8080\nchromium = \"/opt/chromium\"\ncontainer = \"/usr/local/bin/container\"\ntheme = \"farm\"\nplugin_index = \"/i.toml\"\n\n[[plugins]]\nname = \"terminal\"\nurl = \"http://127.0.0.1:5747\"\ntoken = \"t\"\n";
        let c = toml::from_str::<Config>(old).unwrap();
        assert_eq!(c.port, 8080);
        assert!(c.plugins.named() && c.plugin_index.named());
    }
}
