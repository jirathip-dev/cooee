//! The curl-backed client (#4): every outbound HTTP call the server makes (APNs, the connectors, routines' fetches)
//! goes through `curl -K -`, its config on stdin so no secret shows in `ps`; it never follows a redirect.

use std::{
    fmt::Write as _,
    fs,
    io::{BufRead, BufReader, Lines, Write as _},
    path::PathBuf,
    process::{Child, ChildStdout, Stdio},
};

pub use cooee_core::connectors::{Reply, Stream};

/// The [`cooee_core::connectors::Net`] the server hands the connectors: curl.
#[derive(Debug, Clone, Copy, Default)]
pub struct Curl;

impl cooee_core::connectors::Net for Curl {
    fn fetch(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Reply, String> {
        fetch(method, url, headers, body)
    }

    fn stream(
        &self,
        method: &str,
        url: &str,
        headers: &[String],
        body: Option<&[u8]>,
    ) -> Result<Stream, String> {
        stream(method, url, headers, body)
    }
}

fn quoted(v: &str) -> Result<String, String> {
    if v.contains(char::is_control) {
        return Err("a request field has a control character".to_owned());
    }
    Ok(format!(
        "\"{}\"",
        v.replace('\\', "\\\\").replace('"', "\\\"")
    ))
}

/// The schemes `url` may use: https, and plain http only to this Mac (a local MCP server, the tests), so a bearer
/// token never crosses the network in the clear.
fn protocols(url: &str) -> &'static str {
    let Some(rest) = url
        .get(..7)
        .filter(|s| s.eq_ignore_ascii_case("http://"))
        .and(url.get(7..))
    else {
        return "=https";
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    };
    let local = host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    if local { "=https,http" } else { "=https" }
}

#[derive(Default)]
struct Spool(Vec<PathBuf>);

impl Spool {
    fn file(&mut self) -> Result<PathBuf, String> {
        let name = cooee_core::random(16).map_err(|e| e.to_string())?;
        let path = std::env::temp_dir().join(format!("cooee-body-{}", cooee_core::sha256(&name)));
        self.0.push(path.clone());
        Ok(path)
    }
}

impl Drop for Spool {
    fn drop(&mut self) {
        for p in &self.0 {
            fs::remove_file(p).ok();
        }
    }
}

fn request(
    config: &mut String,
    (method, url): (&str, &str),
    headers: &[String],
    body: Option<&[u8]>,
    spool: &mut Spool,
) -> Result<(), String> {
    writeln!(
        config,
        "url = {}\ngloboff\nrequest = {}\nconnect-timeout = 10\nproto = \"{}\"",
        quoted(url)?,
        quoted(method)?,
        protocols(url)
    )
    .ok();
    for h in headers {
        writeln!(config, "header = {}", quoted(h)?).ok();
    }
    match body.map(|b| std::str::from_utf8(b).map(quoted)) {
        None => {}
        Some(Ok(Ok(text))) => writeln!(config, "data-raw = {text}").unwrap_or_default(),
        Some(_) => {
            let path = spool.file()?;
            cooee_core::write_private(&path, body.unwrap_or_default())
                .map_err(|e| e.to_string())?;
            writeln!(
                config,
                "data-binary = {}",
                quoted(&format!("@{}", path.display()))?
            )
            .ok();
        }
    }
    Ok(())
}

fn curl(config: &str) -> Result<Child, String> {
    let mut c = cooee_core::runner::command("curl")
        .args(["-K", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl: {e}"))?;
    if let Some(mut stdin) = c.stdin.take() {
        stdin
            .write_all(config.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    Ok(c)
}

fn start(
    (method, url): (&str, &str),
    headers: &[String],
    body: Option<&[u8]>,
    extra: &str,
) -> Result<(Child, Spool), String> {
    let (mut config, mut spool) = ("silent\nshow-error\n".to_owned(), Spool::default());
    request(&mut config, (method, url), headers, body, &mut spool)?;
    config.push_str(extra);
    Ok((curl(&config)?, spool))
}

/// One POST: its URL, its header lines and its body.
pub type Post = (String, Vec<String>, Vec<u8>);

/// Sends `posts` in parallel (at most 300 at once), each within `max_time` seconds: each one's answer, in order.
pub(crate) fn post_all(
    posts: &[Post],
    max_time: u64,
) -> Result<Vec<Result<Reply, String>>, String> {
    let mut got: Vec<Result<Reply, String>> = posts
        .iter()
        .map(|(url, ..)| Err(format!("{url}: no answer")))
        .collect();
    if posts.is_empty() {
        return Ok(got);
    }
    let mut config = format!(
        "parallel\nparallel-max = {}\nsilent\n",
        posts.len().min(300)
    );
    let (mut spool, mut outs) = (Spool::default(), Vec::new());
    for (i, (url, headers, body)) in posts.iter().enumerate() {
        if i > 0 {
            config.push_str("next\n");
        }
        request(&mut config, ("POST", url), headers, Some(body), &mut spool)?;
        let out = spool.file()?;
        writeln!(
            config,
            "max-time = {max_time}\noutput = {}\nwrite-out = \"%{{urlnum}} %{{http_code}} %{{exitcode}} %{{errormsg}}\\n\"",
            quoted(&out.display().to_string())?
        )
        .ok();
        outs.push(out);
    }
    let out = curl(&config)?
        .wait_with_output()
        .map_err(|e| e.to_string())?;
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut f = line.splitn(4, ' ');
        let (Some(Ok(n)), Some(Ok(status)), Some(exit)) = (
            f.next().map(str::parse::<usize>),
            f.next().map(str::parse::<u16>),
            f.next(),
        ) else {
            continue;
        };
        let (Some(slot), Some(path), Some((url, ..))) = (got.get_mut(n), outs.get(n), posts.get(n))
        else {
            continue;
        };
        *slot = match exit {
            "0" => Ok(Reply {
                status,
                body: fs::read_to_string(path).unwrap_or_default(),
            }),
            _ => Err(format!("{url}: {}", f.next().unwrap_or_default())),
        };
    }
    Ok(got)
}

/// `method` on `url` with `headers` and `body`, within 20 s: the whole answer (a redirect is answered, not followed).
pub fn fetch(
    method: &str,
    url: &str,
    headers: &[String],
    body: Option<&[u8]>,
) -> Result<Reply, String> {
    let extra = "max-time = 20\nwrite-out = \"\\n%{http_code}\"\n";
    let (c, _spool) = start((method, url), headers, body, extra)?;
    let out = c.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    match code.parse() {
        Ok(status) if out.status.success() => Ok(Reply {
            status,
            body: body.to_owned(),
        }),
        _ => Err(format!(
            "{url}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )),
    }
}

/// A streamed answer's body lines; dropping it kills curl and removes its spooled body.
struct Body {
    lines: Lines<BufReader<ChildStdout>>,
    child: Child,
    _spool: Spool,
}

impl Iterator for Body {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        self.lines
            .next()?
            .ok()
            .map(|l| l.trim_end_matches('\r').to_owned())
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
    }
}

/// As [`fetch`], the answer streamed a line at a time.
pub fn stream(
    method: &str,
    url: &str,
    headers: &[String],
    body: Option<&[u8]>,
) -> Result<Stream, String> {
    let (mut child, spool) = start((method, url), headers, body, "include\nno-buffer\n")?;
    let out = child.stdout.take().ok_or("curl: no pipe")?;
    let mut lines = BufReader::new(out).lines();
    let mut head: Vec<String> = Vec::new();
    for l in lines.by_ref().map_while(Result::ok) {
        let l = l.trim_end_matches('\r');
        match l {
            "" if head.first().is_some_and(|s| s.contains(" 100 ")) => head.clear(),
            "" => break,
            l => head.push(l.to_owned()),
        }
    }
    let status = head.first().and_then(|s| s.split(' ').nth(1)?.parse().ok());
    let Some(status) = status else {
        let mut why = String::new();
        if let Some(mut e) = child.stderr.take() {
            std::io::Read::read_to_string(&mut e, &mut why).ok();
        }
        child.kill().ok();
        child.wait().ok();
        return Err(format!("{url}: {}", why.trim()));
    };
    let lines = Box::new(Body {
        lines,
        child,
        _spool: spool,
    });
    Ok(Stream {
        status,
        head,
        lines,
    })
}

#[cfg(test)]
mod tests;
