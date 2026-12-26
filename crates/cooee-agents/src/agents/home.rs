use std::{
    io,
    path::{Path, PathBuf},
};

/// An owner agent's folder: only [`home`] makes one.
#[derive(Debug, Clone)]
pub struct Home(PathBuf);

impl Home {
    /// The folder.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }
}

/// Whether `a` is an avatar: an image (`https://…` or `data:image/…`) or a sprite id.
#[must_use]
pub fn avatar(a: &str) -> bool {
    a.starts_with("https://") || a.starts_with("data:image/") || is_id(a)
}

/// Whether `id` is lowercase letters, digits and `-`, not empty.
#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[must_use]
pub(crate) fn slug(label: &str) -> String {
    let mut name = String::new();
    for c in label.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('-') {
            name.push('-');
        }
    }
    name.trim_end_matches('-').to_owned()
}

#[must_use]
pub fn whole(p: &Path, base: &Path) -> PathBuf {
    match (p.strip_prefix("~"), crate::env_var("HOME")) {
        (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => base.join(p),
    }
}
pub(super) fn dir(config: &Path, id: &str) -> PathBuf {
    config.join("agents").join(id)
}

/// Agent `id`'s folder.
pub fn home(config: &Path, id: &str) -> io::Result<Home> {
    let d = dir(config, id);
    if is_id(id) && d.join("agent.toml").is_file() {
        Ok(Home(d))
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no agent {id}"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::is_id;

    #[test]
    fn ids_are_lowercase_letters_digits_and_hyphens() {
        let long = ["a".repeat(64), "a".repeat(65), "a".repeat(255)];
        let short = ["a", "7", "-", "-a", "a-"];
        for id in short.into_iter().chain(long.iter().map(String::as_str)) {
            assert!(is_id(id), "{id}");
        }
        for id in ["", "A", "a_b", "a b", "a\n", "a.b", "../x", "é"] {
            assert!(!is_id(id), "{id:?}");
        }
    }
}
