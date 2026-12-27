use std::{
    io,
    path::{Path, PathBuf},
};

use super::Config;

/// Changes the roots of the config file at `path` with `change`, from what it holds now to what is given back, the file locked throughout: only its `roots` key is replaced (or added at the top, `~/x` under `$HOME`), so every other line and comment stays.
pub fn change_roots(
    path: &Path,
    change: impl FnOnce(&mut Vec<PathBuf>),
) -> io::Result<Vec<PathBuf>> {
    let _held = crate::locked(path)?;
    let mut roots = Config::load(path).map_err(io::Error::other)?.roots;
    change(&mut roots);
    save(path, &roots)?;
    Ok(roots)
}

fn save(path: &Path, roots: &[PathBuf]) -> io::Result<()> {
    let text = crate::disk::text(path)?.unwrap_or_default();
    let home = crate::env_var("HOME").map(PathBuf::from);
    let roots: Vec<String> = roots
        .iter()
        .map(
            |r| match home.as_deref().and_then(|h| r.strip_prefix(h).ok()) {
                Some(rest) => Path::new("~").join(rest).display().to_string(),
                None => r.display().to_string(),
            },
        )
        .collect();
    let line = format!("roots = {}", serde_json::to_string(&roots)?);
    let table = toml::de::DeTable::parse(&text).map_err(io::Error::other)?;
    let old = table.get_ref().iter().find(|(k, _)| k.get_ref() == "roots");
    let text = match old {
        Some((k, v)) => format!("{}{line}{}", &text[..k.span().start], &text[v.span().end..]),
        None => format!("{line}\n{text}"),
    };
    crate::write_private(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use super::*;

    #[test]
    fn saving_roots_keeps_the_other_lines() {
        let path = crate::scratch::owned(
            env::temp_dir().join(format!("cooee-save-{}.toml", std::process::id())),
        );
        let home = PathBuf::from(crate::env_var("HOME").unwrap());
        let text =
            "# mine\nport = 1\nroots = [\n  \"/a\",\n] # old\n\n[[providers]]\nname = \"x\"\n";
        fs::write(&path, text).unwrap();
        let now = change_roots(&path, |r| {
            assert_eq!(*r, [PathBuf::from("/a")]);
            *r = vec![home.join("P q"), PathBuf::from("/b\"c")];
        });
        assert_eq!(now.unwrap().len(), 2);
        let saved = fs::read_to_string(&path).unwrap();
        assert_eq!(
            saved,
            "# mine\nport = 1\nroots = [\"~/P q\",\"/b\\\"c\"] # old\n\n[[providers]]\nname = \"x\"\n"
        );
        fs::write(&path, "port = 1\n").unwrap();
        change_roots(&path, |r| r.push(home.clone())).unwrap();
        assert_eq!(Config::load(&path).unwrap().roots, [home]);
        fs::remove_file(&path).unwrap();
    }
}
