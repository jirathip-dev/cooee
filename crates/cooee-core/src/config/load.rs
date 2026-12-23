use std::{
    fs, io,
    path::{Path, PathBuf},
};

use super::Config;

/// Why the config file couldn't be read.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{path}: {source}")]
    Read { path: PathBuf, source: io::Error },
    #[error("{path}: {why}")]
    Mcp { path: PathBuf, why: String },
    #[error("{path}: {why}")]
    Invalid { path: PathBuf, why: String },
    #[error("{path}: {source}")]
    Parse {
        path: PathBuf,
        source: toml::de::Error,
    },
}

impl Config {
    /// Instance `instance`'s config: `$XDG_CONFIG_HOME/cooee/<instance>/config.toml`, else under `$HOME/.config`.
    #[must_use]
    pub fn default_path(instance: &str) -> Option<PathBuf> {
        let base = crate::env_var("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| crate::env_var("HOME").map(|home| Path::new(&home).join(".config")))?;
        Some(base.join("cooee").join(instance).join("config.toml"))
    }

    /// The data folder: `data`, else `$XDG_DATA_HOME/cooee/<instance>`, else `$HOME/.local/share/cooee/<instance>`.
    #[must_use]
    pub fn data_dir(&self) -> Option<PathBuf> {
        self.data.clone().or_else(|| {
            let base = crate::env_var("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| {
                    crate::env_var("HOME").map(|home| Path::new(&home).join(".local/share"))
                })?;
            Some(base.join("cooee").join(&self.instance))
        })
    }

    /// The shared state folder for host-level monitoring logs: `$XDG_STATE_HOME/cooee`,
    /// else `$HOME/.local/state/cooee`.
    #[must_use]
    pub fn shared_state_dir() -> Option<PathBuf> {
        let base = crate::env_var("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                crate::env_var("HOME")
                    .filter(|v| !v.is_empty())
                    .map(|home| Path::new(&home).join(".local/state"))
            })?;
        Some(base.join("cooee"))
    }

    /// This instance's state folder: `$XDG_STATE_HOME/cooee` for the default instance (`cooee`),
    /// else `$XDG_STATE_HOME/cooee/<instance>` (falling back to `$HOME/.local/state/...`).
    #[must_use]
    pub fn state_dir(&self) -> Option<PathBuf> {
        let root = Self::shared_state_dir()?;
        if self.instance.is_empty() || self.instance == crate::ops::SERVICE {
            Some(root)
        } else {
            Some(root.join(&self.instance))
        }
    }

    /// Reads `path`; a missing file gives the defaults. `instance` stays the default: the caller sets it (`cooee --instance`), as `data_dir` reads it.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let config: Self = toml::from_str(&text).map_err(|source| ConfigError::Parse {
            path: path.to_owned(),
            source,
        })?;
        crate::note_retired(config.chromium, "chromium", path);
        crate::note_retired(config.container, "container", path);
        crate::note_retired(config.plugins, "plugins", path);
        crate::note_retired(config.plugin_index, "plugin_index", path);
        crate::note_retired(config.theme, "theme", path);
        crate::mcp::check(&config.mcp).map_err(|why| ConfigError::Mcp {
            path: path.to_owned(),
            why,
        })?;
        check_providers(config.providers.as_deref()).map_err(|why| ConfigError::Invalid {
            path: path.to_owned(),
            why,
        })?;
        let home = crate::env_var("HOME").map(PathBuf::from);
        let roots = config
            .roots
            .iter()
            .map(|r| match (r.strip_prefix("~"), &home) {
                (Ok(rest), Some(home)) => home.join(rest),
                _ => r.clone(),
            });
        Ok(Self {
            dir: path.parent().map(Path::to_owned),
            path: Some(path.to_owned()),
            roots: roots.collect(),
            ..config
        })
    }
}

/// Checks `[[providers]]` as [`crate::provider::specs`] reads them, before shed's catalog is known: a row that
/// names no `agent` may be a partial override of a provider only the catalog has, which fills it in at runtime.
fn check_providers(rows: Option<&[toml::Table]>) -> Result<(), String> {
    let rows = rows.map(|rows| {
        rows.iter()
            .map(|r| {
                let mut r = r.clone();
                if let Some(name) = r.get("name").cloned().filter(|_| !r.contains_key("agent")) {
                    r.insert("agent".to_owned(), name);
                }
                r
            })
            .collect::<Vec<_>>()
    });
    crate::provider::specs(rows.as_deref(), &shed_catalog::Catalog::default()).map(drop)
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    #[test]
    fn roots_under_home_are_expanded() {
        let path = crate::scratch::owned(
            env::temp_dir().join(format!("cooee-roots-{}.toml", std::process::id())),
        );
        fs::write(&path, r#"roots = ["~/Projects", "~", "/srv/~x"]"#).unwrap();
        let roots = Config::load(&path).unwrap().roots;
        fs::remove_file(&path).unwrap();
        let home = PathBuf::from(crate::env_var("HOME").unwrap());
        assert_eq!(
            roots,
            [home.join("Projects"), home, PathBuf::from("/srv/~x")]
        );
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = crate::scratch::owned(
            env::temp_dir().join(format!("cooee-no-config-{}.toml", std::process::id())),
        );
        assert_eq!(
            Config::load(&path).unwrap(),
            Config {
                dir: Some(env::temp_dir()),
                path: Some(path.clone()),
                ..Config::default()
            }
        );
    }

    fn load_text(name: &str, text: &str) -> Result<Config, ConfigError> {
        let path = crate::scratch::owned(
            env::temp_dir().join(format!("cooee-{name}-{}.toml", std::process::id())),
        );
        fs::write(&path, text).unwrap();
        let config = Config::load(&path);
        fs::remove_file(&path).unwrap();
        config
    }

    #[test]
    fn a_bad_provider_row_is_refused() {
        let err = load_text(
            "bad-provider",
            "[[providers]]\nname = \"x\"\nbase = \"nope\"\n",
        );
        assert!(matches!(err, Err(ConfigError::Invalid { .. })), "{err:?}");
        let typed = load_text(
            "typed-provider",
            "[[providers]]\nname = \"x\"\ncheapest = 1\n",
        );
        assert!(
            matches!(typed, Err(ConfigError::Invalid { .. })),
            "{typed:?}"
        );
    }

    #[test]
    fn a_partial_row_over_a_provider_only_shed_knows_is_kept() {
        let row = "[[providers]]\nname = \"opencode\"\ncheapest = \"small\"\n";
        let config = load_text("catalog-provider", row).unwrap();
        assert_eq!(config.providers.unwrap().len(), 1);
    }

    #[test]
    fn hooks_are_typed_and_a_misspelled_key_is_refused() {
        let hooks =
            "[hooks]\nbind = \"127.0.0.1:4748\"\nurl = \"https://m.ts.net:8443/hooks/github\"\n";
        let config = load_text("hooks", hooks).unwrap();
        let hooks = config.hooks.unwrap();
        assert_eq!(hooks.bind.port(), 4748);
        assert_eq!(hooks.api, "https://api.github.com");
        let typo = "[hooks]\nbind = \"127.0.0.1:4748\"\nurl = \"u\"\napi_url = \"x\"\n";
        let err = load_text("hooks-typo", typo);
        assert!(matches!(err, Err(ConfigError::Parse { .. })), "{err:?}");
    }

    #[test]
    fn state_dir_isolates_named_instances_while_shared_state_dir_stays_generic() {
        let shared = Config::shared_state_dir().unwrap();
        let default_cfg = Config::default();
        assert_eq!(default_cfg.state_dir().as_ref(), Some(&shared));

        let alpha = Config {
            instance: "alpha".to_owned(),
            ..Config::default()
        };
        let beta = Config {
            instance: "beta".to_owned(),
            ..Config::default()
        };
        assert_eq!(alpha.state_dir(), Some(shared.join("alpha")));
        assert_eq!(beta.state_dir(), Some(shared.join("beta")));
        assert_ne!(alpha.state_dir(), beta.state_dir());
    }
}
