//! Secrets (#163, #1043): the keychain on macOS, else 0600 files; which persona used which, never a value.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};
pub use shed_secrets::WAIT;
use shed_secrets::{Error, Place, Secret, Store};

/// The code-signing identity every install signs cooee with (q1261): an Apple-issued one, whose team the keychain keeps the item for (a self-signed one ties it to one build).
pub(crate) const IDENTITY: &str = "Apple Development";

fn store(data: &Path) -> Store {
    let hash = crate::sha256(data.as_os_str().as_encoded_bytes());
    let prefix = hash.get(..16).unwrap_or(&hash);
    Store::open(Place {
        service: "cooee-secret".to_owned(),
        prefix: format!("{prefix}-"),
        files: data.join("secrets"),
    })
}

fn io_err(e: Error) -> io::Error {
    match e {
        Error::Locked => io::Error::new(io::ErrorKind::TimedOut, e.to_string()),
        Error::Unsigned => io::Error::other(format!(
            "this cooee isn't signed with {IDENTITY}, so its next build couldn't read the secret: \
             install it with scripts/install.sh"
        )),
        Error::Refused(why) => io::Error::other(format!(
            "the keychain refused cooee ({why}): install a signed cooee (scripts/install.sh)"
        )),
        Error::Io(e) => e,
        other => io::Error::other(other.to_string()),
    }
}

/// Secret `name`: the keychain's (macOS), else its file (its last newline dropped).
pub fn get(data: &Path, name: &str) -> io::Result<Option<String>> {
    Ok(store(data)
        .get(name)
        .map_err(io_err)?
        .map(|s| s.expose().to_owned()))
}

/// Saves secret `name`: in the keychain on macOS (a signed cooee only), else in its file (0600).
pub fn set(data: &Path, name: &str, value: &str) -> io::Result<()> {
    let secret = Secret::new(value.to_owned()).map_err(io_err)?;
    store(data).set(name, &secret).map_err(io_err)
}

/// The name persona `persona`'s secret `name` is saved under (#163): no `secret:<NAME>` of an env can name it.
#[must_use]
pub fn persona(persona: &str, name: &str) -> String {
    format!("{persona}.{name}")
}

/// Persona `persona`'s saved secrets, each as its variable and value (#163).
pub(crate) fn of_persona(data: &Path, persona: &str) -> io::Result<Vec<(String, String)>> {
    let mine = format!("{persona}.");
    let mut vars = Vec::new();
    for name in saved(data)? {
        if let Some(var) = name.strip_prefix(&mine).filter(|v| !v.contains('.'))
            && let Some(v) = get(data, &name)?
        {
            vars.push((var.to_owned(), v));
        }
    }
    Ok(vars)
}

/// Removes secret `name` from the keychain (macOS) and its file, and its uses; one already gone is no error.
pub fn remove(data: &Path, name: &str) -> io::Result<()> {
    store(data).remove(name).map_err(io_err)?;
    edit_uses(data, |u| {
        u.remove(name);
    })
}

#[derive(Default, Serialize, Deserialize)]
struct Use {
    by: BTreeSet<String>,
    last: u64,
}

type Uses = BTreeMap<String, Use>;

static USES: Mutex<()> = Mutex::new(());

fn uses_file(data: &Path) -> std::path::PathBuf {
    data.join("secret-uses.json")
}

fn uses(data: &Path) -> Uses {
    std::fs::read(uses_file(data))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn edit_uses(data: &Path, f: impl FnOnce(&mut Uses)) -> io::Result<()> {
    let _held = USES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut u = uses(data);
    f(&mut u);
    crate::write_private(&uses_file(data), &serde_json::to_vec(&u)?)
}

/// Whether persona `persona` has used secret `name` before: its first use asks the owner (#1043).
#[must_use]
pub fn known(data: &Path, name: &str, persona: &str) -> bool {
    uses(data).get(name).is_some_and(|u| u.by.contains(persona))
}

/// Notes that persona `persona` used secret `name` now.
pub fn used(data: &Path, name: &str, persona: &str) -> io::Result<()> {
    edit_uses(data, |u| {
        let entry = u.entry(name.to_owned()).or_default();
        entry.by.insert(persona.to_owned());
        entry.last = crate::clock::unix_now();
    })
}

/// A saved secret as the Secrets sheet lists it: its name, whose it is, who used it and when; never its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct Listed {
    /// The name it is saved under (`FLIGHTS_KEY`, `coder.SITE_KEY`, `connector.linear.main`).
    pub key: String,
    /// Its variable's or account's name.
    pub name: String,
    /// The persona it was saved for.
    pub persona: Option<String>,
    /// The connector whose sign-in it is.
    pub connector: Option<String>,
    /// The personas that used it.
    pub used_by: Vec<String>,
    /// When it was last used, in unix seconds.
    pub last_used: Option<u64>,
}

fn listed(key: String, uses: &Uses) -> Listed {
    let (mut persona, mut connector, mut name) = (None, None, key.clone());
    if let Some(rest) = key.strip_prefix("connector.") {
        let (c, account) = rest.split_once('.').unwrap_or((rest, ""));
        (connector, name) = (Some(c.to_owned()), account.to_owned());
    } else if let Some((p, n)) = key.split_once('.') {
        (persona, name) = (Some(p.to_owned()), n.to_owned());
    }
    let seen = uses.get(&key);
    Listed {
        used_by: seen.map_or_else(Vec::new, |u| u.by.iter().cloned().collect()),
        last_used: seen.map(|u| u.last),
        key,
        name,
        persona,
        connector,
    }
}

/// Every saved secret of `data` by name (#1043): read from the store's names and the uses file, never a value.
pub fn list(data: &Path) -> io::Result<Vec<Listed>> {
    let uses = uses(data);
    let shown = |n: &String| !n.starts_with('.') && !n.starts_with("connector-client.");
    Ok(saved(data)?
        .into_iter()
        .filter(shown)
        .map(|n| listed(n, &uses))
        .collect())
}

/// The names of the secrets saved for `data` a `secret:<NAME>` can spell: a dotted one (a connector's) is not.
pub fn names(data: &Path) -> io::Result<Vec<String>> {
    saved(data).map(|n| n.into_iter().filter(|n| !n.contains('.')).collect())
}

fn saved(data: &Path) -> io::Result<Vec<String>> {
    Ok(store(data)
        .saved()
        .map_err(io_err)?
        .into_iter()
        .map(|s| s.name)
        .collect())
}

/// Moves every secret file of `data` into the keychain (macOS), each read back before its file is shredded: the names moved.
pub fn migrate(data: &Path) -> io::Result<Vec<String>> {
    store(data).adopt_files().map_err(io_err)
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt as _, path::PathBuf};

    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = crate::scratch::owned(
            std::env::temp_dir().join(format!("cooee-secrets-{name}-{}", std::process::id())),
        );
        fs::remove_dir_all(&d).ok();
        fs::create_dir_all(d.join("secrets")).unwrap();
        d
    }

    fn write_0600(path: &Path, value: &str) {
        crate::write_private(path, value.as_bytes()).unwrap();
    }

    #[test]
    fn existing_layout_file_is_read_removed_and_never_printed() {
        let data = scratch("layout");
        let secret = "s3cret-value-never-printed";
        write_0600(&data.join("secrets/TOKEN"), &format!("{secret}\n"));
        write_0600(&data.join("secrets/KEEP"), "k\n");
        assert_eq!(get(&data, "TOKEN").unwrap().as_deref(), Some(secret));
        remove(&data, "TOKEN").unwrap();
        assert_eq!(get(&data, "TOKEN").unwrap(), None);
        assert!(!data.join("secrets/TOKEN").exists());
        remove(&data, "TOKEN").unwrap();
        assert_eq!(get(&data, "KEEP").unwrap().as_deref(), Some("k"));

        let wide = data.join("secrets/WIDE");
        fs::write(&wide, format!("{secret}\n")).unwrap();
        fs::set_permissions(&wide, fs::Permissions::from_mode(0o644)).unwrap();
        let err = get(&data, "WIDE").unwrap_err().to_string();
        assert!(err.contains("0600"), "{err}");
        assert!(!err.contains(secret), "{err}");
    }

    #[test]
    fn a_persona_is_known_to_a_secret_only_after_its_own_use_and_a_removal_forgets_it() {
        let data = scratch("uses");
        assert!(!known(&data, "TOKEN", "coder"));
        used(&data, "TOKEN", "coder").unwrap();
        assert!(known(&data, "TOKEN", "coder"));
        assert!(
            !known(&data, "TOKEN", "writer"),
            "another persona asks again"
        );
        assert!(!known(&data, "OTHER", "coder"), "another secret asks again");
        remove(&data, "TOKEN").unwrap();
        assert!(
            !known(&data, "TOKEN", "coder"),
            "a new secret under its name asks again"
        );
    }

    #[test]
    fn a_listed_secret_names_its_persona_or_connector_and_last_use() {
        let data = scratch("listed");
        used(&data, "coder.SITE_KEY", "coder").unwrap();
        let uses = uses(&data);
        let site = listed("coder.SITE_KEY".to_owned(), &uses);
        assert_eq!(
            (site.name.as_str(), site.persona.as_deref(), site.used_by),
            ("SITE_KEY", Some("coder"), vec!["coder".to_owned()])
        );
        assert!(site.last_used.is_some_and(|t| t > 0));
        let linear = listed("connector.linear.main".to_owned(), &uses);
        assert_eq!(
            (
                linear.name.as_str(),
                linear.connector.as_deref(),
                linear.persona
            ),
            ("main", Some("linear"), None)
        );
        let shared = listed("TOKEN".to_owned(), &uses);
        assert_eq!(
            (shared.persona, shared.connector, shared.last_used),
            (None, None, None)
        );
    }

    #[test]
    fn locked_keychain_error_maps_to_timed_out() {
        let e = io_err(Error::Locked);
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert!(e.to_string().contains("did not answer"), "{e}");
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn linux_keeps_secrets_in_their_0600_file() {
        let data = scratch("linux");
        set(&data, "TOKEN", "s3cret").unwrap();
        let path = data.join("secrets/TOKEN");
        assert_eq!(fs::read_to_string(&path).unwrap(), "s3cret");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(get(&data, "TOKEN").unwrap().as_deref(), Some("s3cret"));
        write_0600(&data.join("secrets/.run-x"), "handoff");
        write_0600(&data.join("secrets/connector.linear.main"), "{}");
        assert_eq!(names(&data).unwrap(), ["TOKEN"]);
        assert_eq!(migrate(&data).unwrap(), Vec::<String>::new());
        assert!(path.exists());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_unsigned_cooee_leaves_the_file_and_says_why() {
        let data = scratch("unsigned");
        let secret = "s3cret-unsigned";
        write_0600(&data.join("secrets/TOKEN"), &format!("{secret}\n"));
        let e = migrate(&data).unwrap_err();
        assert!(e.to_string().contains("isn't signed"), "{e}");
        assert!(!e.to_string().contains(secret), "{e}");
        assert_eq!(
            fs::read_to_string(data.join("secrets/TOKEN")).unwrap(),
            format!("{secret}\n")
        );
        assert_eq!(get(&data, "TOKEN").unwrap().as_deref(), Some(secret));
    }
}
