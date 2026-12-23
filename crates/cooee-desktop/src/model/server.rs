//! Which cooee this window talks to: its address (a small file in the app's folder) and the token pairing gave it
//! (a secret: the keychain on macOS, through core's [`secrets`](cooee_auth::secrets)). `COOEE_SERVER` and
//! `COOEE_TOKEN` override both, for a development server.

use std::io;
use std::path::{Path, PathBuf};

use cooee_ffi::models::Server;
use serde::{Deserialize, Serialize};

/// Where `cooee serve` listens on this Mac by default.
pub(crate) const LOCAL: &str = "http://127.0.0.1:4747";

/// The secret the token is kept under.
const TOKEN: &str = "desktop.token";

/// What's saved besides the token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Saved {
    url: String,
}

/// The app's folder: `~/Library/Application Support/cooee-desktop` (`$XDG_DATA_HOME` or `~/.local/share` elsewhere).
#[must_use]
pub fn folder() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_default(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/cooee-desktop");
    }
    std::env::var_os("XDG_DATA_HOME")
        .map_or_else(|| home.join(".local/share"), PathBuf::from)
        .join("cooee-desktop")
}

/// The server to open with: the environment's, else the saved one with its token; `None` until one was paired.
pub fn load(folder: &Path) -> io::Result<Option<Server>> {
    let env = |k| std::env::var(k).ok().filter(|v: &String| !v.is_empty());
    if let Some(url) = env("COOEE_SERVER") {
        return Ok(Some(Server {
            url,
            token: env("COOEE_TOKEN"),
        }));
    }
    let saved = match std::fs::read(folder.join("server.json")) {
        Ok(bytes) => serde_json::from_slice::<Saved>(&bytes).map_err(io::Error::other)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let token = cooee_auth::secrets::get(folder, TOKEN)?;
    Ok(token.map(|token| Server {
        url: saved.url,
        token: Some(token),
    }))
}

/// Keeps `server`: its address in the folder, its token as a secret.
pub fn save(folder: &Path, server: &Server) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let saved = Saved {
        url: server.url.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&saved).map_err(io::Error::other)?;
    cooee_base::write_private(&folder.join("server.json"), &bytes)?;
    match &server.token {
        Some(token) => cooee_auth::secrets::set(folder, TOKEN, token),
        None => cooee_auth::secrets::remove(folder, TOKEN),
    }
}

/// What the owner typed as the address: `host:port` gets `http://`, a bare host gets cooee's port too.
#[must_use]
pub fn address(typed: &str) -> String {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return LOCAL.to_owned();
    }
    if typed.contains("://") {
        return typed.to_owned();
    }
    let has_port = typed
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.parse::<u16>().is_ok());
    if has_port {
        format!("http://{typed}")
    } else {
        format!("http://{typed}:4747")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_address_becomes_a_url() {
        assert_eq!(address(""), LOCAL);
        assert_eq!(address("mac.tail.example"), "http://mac.tail.example:4747");
        assert_eq!(address("10.0.0.2:9000/"), "http://10.0.0.2:9000");
        assert_eq!(
            address("https://mac.tail.example"),
            "https://mac.tail.example"
        );
    }

    #[test]
    fn nothing_saved_is_none() {
        let dir = std::env::temp_dir().join(format!("cooee-desktop-test-{}", std::process::id()));
        if std::env::var_os("COOEE_SERVER").is_none() {
            assert_eq!(load(&dir).unwrap(), None);
        }
    }
}
