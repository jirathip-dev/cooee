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
        config.chromium.note("chromium", path);
        config.container.note("container", path);
        config.plugins.note("plugins", path);
        config.plugin_index.note("plugin_index", path);
        config.theme.note("theme", path);
        // #3 (Wave 3) checks `[[mcp]]` and `[[providers]]` here against the MCP registry and shed's catalog.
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
}
