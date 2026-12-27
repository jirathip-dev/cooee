#[cfg(test)]
mod tests;

use std::{
    fs, io,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use cooee_base::{lock_file, sha256, write_private};

const IMAGE: [(&str, &str); 18] = [
    ("Containerfile", include_str!("../image/Containerfile")),
    ("sshd_config", include_str!("../image/sshd_config")),
    ("start", include_str!("../image/start")),
    ("ready", include_str!("../image/ready")),
    ("tools", include_str!("../image/tools")),
    ("desktop", include_str!("../image/desktop")),
    ("openbox.xml", include_str!("../image/openbox.xml")),
    ("policy.json", include_str!("../image/policy.json")),
    ("browser", include_str!("../image/browser")),
    ("screen", include_str!("../image/screen")),
    ("wire.py", include_str!("../image/wire.py")),
    ("places.py", include_str!("../image/places.py")),
    ("page.py", include_str!("../image/page.py")),
    ("display.py", include_str!("../image/display.py")),
    ("outline.js", include_str!("../image/outline.js")),
    ("fill.js", include_str!("../image/fill.js")),
    ("choose.js", include_str!("../image/choose.js")),
    ("scroll.js", include_str!("../image/scroll.js")),
];

/// Where one cooee keeps its computer's keys and settings, and what the computer is called.
#[derive(Debug, Clone)]
pub struct Place {
    dir: PathBuf,
    name: String,
}

impl Place {
    /// The computer of the cooee named `instance`, whose data folder is `data`.
    #[must_use]
    pub fn new(data: &Path, instance: &str) -> Self {
        let name = match instance {
            "" | "cooee" => "cooee-computer".to_owned(),
            other => format!("cooee-computer-{other}"),
        };
        Self {
            dir: data.join("computer"),
            name,
        }
    }

    /// The container's name, which is also its SSH name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The SSH settings that reach it, written once cooee is let in.
    #[must_use]
    pub fn ssh_config(&self) -> PathBuf {
        self.dir.join("ssh_config")
    }

    /// Whether the owner turned it on.
    #[must_use]
    pub fn wanted(&self) -> bool {
        self.dir.join("on").exists()
    }

    pub(crate) fn open(&self) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700))
    }

    pub(crate) fn making(&self) -> io::Result<fs::File> {
        lock_file(&self.dir.join("making"))
    }

    pub(crate) fn want(&self, on: bool) -> io::Result<()> {
        let mark = self.dir.join("on");
        if on {
            return write_private(&mark, b"");
        }
        match fs::remove_file(mark) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    pub(crate) fn web(&self) -> PathBuf {
        self.dir.join("web.sock")
    }

    pub(crate) fn door(&self) -> PathBuf {
        self.dir.join("tools.sock")
    }

    pub(crate) fn key(&self) -> PathBuf {
        self.dir.join("key")
    }

    pub(crate) fn known(&self) -> PathBuf {
        self.dir.join("known_hosts")
    }

    pub(crate) fn home(&self) -> String {
        format!("{}-home", self.name)
    }

    pub(crate) fn image() -> String {
        let all: String = IMAGE.iter().map(|(_, text)| *text).collect();
        let hash: String = sha256(all.as_bytes()).chars().take(12).collect();
        format!("cooee-computer:{hash}")
    }

    pub(crate) fn write_image(&self) -> io::Result<PathBuf> {
        let dir = self.dir.join("image");
        for (name, text) in IMAGE {
            write_private(&dir.join(name), text.as_bytes())?;
        }
        Ok(dir)
    }

    pub(crate) fn write_ssh(&self, tool: &Path, host_key: &str) -> io::Result<()> {
        let known = format!("{} {host_key}\n", self.name);
        write_private(&self.known(), known.as_bytes())?;
        write_private(&self.ssh_config(), self.ssh(tool).as_bytes())
    }

    fn ssh(&self, tool: &Path) -> String {
        let quoted = |p: &Path| format!("\"{}\"", p.display());
        [
            format!("Host {}", self.name),
            "  User bot".to_owned(),
            format!("  HostKeyAlias {}", self.name),
            format!("  IdentityFile {}", quoted(&self.key())),
            "  IdentitiesOnly yes".to_owned(),
            "  IdentityAgent none".to_owned(),
            format!("  UserKnownHostsFile {}", quoted(&self.known())),
            "  GlobalKnownHostsFile /dev/null".to_owned(),
            "  StrictHostKeyChecking yes".to_owned(),
            "  ForwardAgent no".to_owned(),
            format!(
                "  ProxyCommand {} exec -i -u root {} /usr/sbin/sshd -i -f /etc/ssh/cooee_sshd_config",
                quoted(tool),
                self.name
            ),
            String::new(),
        ]
        .join("\n")
    }
}
