//! `cooee serve` on a free port against the fake shed (legacy `tests/support/cooee.rs`), paired, and a bare
//! HTTP/1.0 client for the typed `/api/v1` API: every call path here is below [`API`].

use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

use serde::{Serialize, de::DeserializeOwned};

/// Where the typed API lives.
pub const API: &str = "/api/v1";

/// A running `cooee serve`, paired: `cookie` goes with every call.
pub struct Cooee {
    /// The server (none: a second client of another's).
    pub child: Option<Child>,
    pub addr: String,
    pub config: PathBuf,
    pub cookie: String,
}

/// An answer: its status, its head (lowercased header names) and its body.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Reply {
    /// The body as text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body decoded through core's codec, which must work.
    pub fn typed<T: DeserializeOwned>(&self) -> T {
        cooee_core::api::decode(&self.body).unwrap_or_else(|e| panic!("{e}: {}", self.text()))
    }

    /// Header `name`'s value (lowercase name).
    pub fn header(&self, name: &str) -> Option<&str> {
        let prefix = format!("{name}: ");
        self.head
            .lines()
            .find_map(|l| l.strip_prefix(prefix.as_str()))
    }
}

impl Cooee {
    /// `cooee serve` with data in `dir/data`, the shed at `shed`, root `dir/root`, no providers and `extra` config
    /// lines; its stderr in `dir/cooee.err`. Paired.
    pub fn start(dir: &Path, shed: &Path, extra: &str) -> Self {
        let mut cooee = Self::unpaired(dir, shed, extra);
        let token = cooee.pair().expect("pairing");
        cooee.cookie = format!("cooee={token}");
        cooee
    }

    /// [`Cooee::start`] without pairing.
    pub fn unpaired(dir: &Path, shed: &Path, extra: &str) -> Self {
        Self::unpaired_with(dir, shed, &dir.join("state"), None, extra)
    }

    /// [`Cooee::unpaired`] with an explicit `XDG_STATE_HOME` and optional `--instance` name.
    pub fn unpaired_with(
        dir: &Path,
        shed: &Path,
        state: &Path,
        instance: Option<&str>,
        extra: &str,
    ) -> Self {
        let root = dir.join("root");
        fs::create_dir_all(root.join("project")).unwrap();
        let q = |p: &Path| format!("{:?}", p.to_string_lossy());
        let providers = if extra.contains("providers") {
            ""
        } else {
            "providers = []\n"
        };
        let toml = format!(
            "port = 0\ndata = {}\nroots = [{}]\nshed = {}\nshed_dir = {}\n{providers}{extra}",
            q(&dir.join("data")),
            q(&root),
            q(&shed.join("shed")),
            q(shed),
        );
        let config = dir.join("config.toml");
        fs::write(&config, toml).unwrap();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_cooee"));
        cmd.env("XDG_STATE_HOME", state)
            .arg("--config")
            .arg(&config);
        if let Some(name) = instance {
            cmd.arg("--instance").arg(name);
        }
        let mut child = cmd
            .arg("serve")
            .stdout(Stdio::piped())
            .stderr(fs::File::create(dir.join("cooee.err")).unwrap())
            .process_group(0)
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let addr = line
            .trim()
            .strip_prefix("cooee: listening on http://")
            .unwrap_or_else(|| {
                panic!(
                    "{line}: {}",
                    fs::read_to_string(dir.join("cooee.err")).unwrap_or_default()
                )
            })
            .to_owned();
        Self {
            child: Some(child),
            addr,
            config,
            cookie: String::new(),
        }
    }

    /// Another, unpaired client of the same server.
    pub fn stranger(&self) -> Self {
        Self {
            child: None,
            addr: self.addr.clone(),
            config: self.config.clone(),
            cookie: String::new(),
        }
    }

    /// Runs `cooee <args>` on this config: its stdout, which must succeed.
    pub fn cli(&self, args: &[&str]) -> String {
        let mut c = Command::new(env!("CARGO_BIN_EXE_cooee"));
        let out = c
            .arg("--config")
            .arg(&self.config)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// `cooee pair`, then its code typed in: the new device's token, if it paired.
    pub fn pair(&self) -> Option<String> {
        let out = self.cli(&["pair"]);
        let code: String = out
            .lines()
            .find_map(|l| l.strip_prefix("code  "))?
            .chars()
            .take(7)
            .filter(char::is_ascii_digit)
            .collect();
        let r = self.send("POST", "/pair", &[], &serde_json::json!({ "code": code }));
        let cookie = r.header("set-cookie")?.strip_prefix("cooee=")?;
        Some(cookie.split(';').next().unwrap().to_owned())
    }

    /// One request to the full `path` with exactly these headers (and `Host: <addr>` unless given).
    pub fn raw(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
        let mut stream = TcpStream::connect(&self.addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        let mut request = Vec::new();
        write!(request, "{method} {path} HTTP/1.0\r\n").unwrap();
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            write!(request, "Host: {}\r\n", self.addr).unwrap();
        }
        for (k, v) in headers {
            write!(request, "{k}: {v}\r\n").unwrap();
        }
        write!(request, "Content-Length: {}\r\n\r\n", body.len()).unwrap();
        request.extend_from_slice(body);
        stream.write_all(&request).unwrap();
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        let at = response.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8_lossy(response.get(..at).unwrap())
            .lines()
            .map(|l| match l.split_once(": ") {
                Some((k, v)) => format!("{}: {v}", k.to_ascii_lowercase()),
                None => l.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let status = head.get(9..12).unwrap().parse().unwrap();
        Reply {
            status,
            head,
            body: response.get(at + 4..).unwrap().to_vec(),
        }
    }

    /// `method` on `path` below [`API`] with `body` (through core's codec) and `extra` headers, as this device.
    pub fn send<T: Serialize>(
        &self,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: &T,
    ) -> Reply {
        let body = cooee_core::api::encode(body).unwrap();
        let mut headers = vec![("Content-Type", cooee_core::api::codec::CONTENT_TYPE)];
        if !self.cookie.is_empty() {
            headers.push(("Cookie", self.cookie.as_str()));
        }
        headers.extend_from_slice(extra);
        self.raw(method, &format!("{API}{path}"), &headers, &body)
    }

    /// GET `path` below [`API`] as this device.
    pub fn get(&self, path: &str) -> Reply {
        let headers: Vec<(&str, &str)> = if self.cookie.is_empty() {
            Vec::new()
        } else {
            vec![("Cookie", self.cookie.as_str())]
        };
        self.raw("GET", &format!("{API}{path}"), &headers, b"")
    }

    /// GET `path` decoded, which must answer 200.
    pub fn typed<T: DeserializeOwned>(&self, path: &str) -> T {
        let r = self.get(path);
        assert_eq!(r.status, 200, "{path}: {}", r.text());
        r.typed()
    }

    /// POST `body` to `path`, which must answer 200: the answer decoded.
    pub fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> T {
        let r = self.send("POST", path, &[], body);
        assert_eq!(r.status, 200, "{path}: {}", r.text());
        r.typed()
    }

    /// Opens the event stream at `path` below [`API`], with `extra` header lines: past its head.
    pub fn sse(&self, path: &str, extra: &str) -> BufReader<TcpStream> {
        let mut stream = TcpStream::connect(&self.addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        write!(
            stream,
            "GET {API}{path} HTTP/1.0\r\nHost: {}\r\nCookie: {}\r\n{extra}\r\n",
            self.addr, self.cookie
        )
        .unwrap();
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 2 {
            line.clear();
        }
        reader
    }
}

impl Drop for Cooee {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let group = format!("-{}", child.id());
        let signal = |sig: &str| {
            Command::new("kill")
                .args([sig, "--", &group])
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        };
        signal("-TERM");
        let (tx, rx) = std::sync::mpsc::channel();
        let waiter = thread::spawn(move || {
            child.wait().ok();
            tx.send(()).ok();
        });
        if rx.recv_timeout(Duration::from_secs(5)).is_err() {
            signal("-KILL");
            rx.recv_timeout(Duration::from_secs(5)).ok();
        }
        if signal("-0") {
            signal("-KILL");
        }
        waiter.join().ok();
    }
}
