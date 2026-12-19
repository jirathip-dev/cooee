//! Where a persona's mail is read and sent: a catch-all router's kept mail, or IMAP, and SMTP, through `curl`.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::Stdio,
};

use super::{Backend, FILES, Inbox, Mail, file, load, save};
use std::sync::PoisonError;

/// The backend of `persona`'s `inbox`, its password read from `data`'s secrets.
pub fn open(data: &Path, persona: &str, inbox: &Inbox) -> Result<Box<dyn Backend>, String> {
    let password = if inbox.password.is_empty() {
        String::new()
    } else {
        crate::secrets::get(data, &inbox.password)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("no secret:{}", inbox.password))?
    };
    let smtp = Smtp {
        inbox: inbox.clone(),
        password,
        out: data.join("mail").join(format!("{persona}.eml")),
    };
    Ok(if inbox.hook.is_empty() {
        Box::new(Imap(smtp))
    } else {
        Box::new(Hooked {
            file: file(data, persona),
            smtp,
        })
    })
}

struct Hooked {
    file: PathBuf,
    smtp: Smtp,
}

impl Backend for Hooked {
    fn mails(&self) -> Result<Vec<Mail>, String> {
        Ok(load(&self.file))
    }

    fn open(&self, id: &str) -> Result<String, String> {
        let _held = FILES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut mails = load(&self.file);
        let m = mails.iter_mut().find(|m| m.id == id);
        let m = m.ok_or_else(|| format!("NO_MAIL: no mail {id}"))?;
        m.read = true;
        let mut text = m.text.clone();
        for (name, body) in &m.attachments {
            text = text + "\n\nAttachment " + name + ":\n" + body;
        }
        save(&self.file, &mails).map(|()| text)
    }

    fn send(&self, to: &str, subject: &str, text: &str) -> Result<(), String> {
        self.smtp.send(to, subject, text)
    }
}

struct Smtp {
    inbox: Inbox,
    password: String,
    out: PathBuf,
}

/// Where send `id` of the persona whose drafts are named after `out` (`mail/ada.eml`) writes its message: its own file
/// (`mail/ada-<id>.eml`), so two sends at once never upload each other's.
fn draft(out: &Path, id: &str) -> PathBuf {
    let stem = out.file_stem().unwrap_or_default().to_string_lossy();
    out.with_file_name(format!("{stem}-{id}.eml"))
}

fn quoted(s: &str) -> String {
    let s = s.replace('\\', "\\\\").replace('"', "\\\"");
    format!("\"{}\"", s.replace('\n', "\\n"))
}

impl Smtp {
    fn curl(&self, url: &str, extra: &str) -> Result<String, String> {
        let mut config = format!("silent\nshow-error\nmax-time = 30\nurl = {}\n", quoted(url));
        if !self.inbox.user.is_empty() {
            let user = format!("{}:{}", self.inbox.user, self.password);
            config = config + "user = " + &quoted(&user) + "\n";
        }
        config.push_str(extra);
        let mut c = crate::runner::command("curl")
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
        let out = c.wait_with_output().map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
        }
    }

    fn send(&self, to: &str, subject: &str, text: &str) -> Result<(), String> {
        if self.inbox.smtp.is_empty() {
            return Err("NO_SMTP: this inbox has no smtp to send through".to_owned());
        }
        let id = crate::bytes::hex(&crate::random(16).map_err(|e| e.to_string())?);
        let message = super::message::message(
            (&self.inbox.address, to),
            (subject, text),
            (crate::routines::runtime::now(), &id),
        );
        let draft = draft(&self.out, &id);
        crate::write_private(&draft, message.as_bytes()).map_err(|e| e.to_string())?;
        let extra = format!(
            "mail-from = {}\nmail-rcpt = {}\nupload-file = {}\n",
            quoted(&self.inbox.address),
            quoted(to),
            quoted(&draft.to_string_lossy())
        );
        let sent = self.curl(&self.inbox.smtp, &extra);
        fs::remove_file(&draft).ok();
        sent.map(|_| ())
    }
}

struct Imap(Smtp);

impl Backend for Imap {
    fn mails(&self) -> Result<Vec<Mail>, String> {
        let url = &self.0.inbox.imap;
        let all = self.0.curl(url, "request = \"UID SEARCH ALL\"\n")?;
        let uids: Vec<u64> = all
            .split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect();
        let (Some(lo), Some(hi)) = (uids.iter().rev().take(50).min(), uids.last()) else {
            return Ok(Vec::new());
        };
        let fetch = format!(
            "request = \"UID FETCH {lo}:{hi} (UID FLAGS BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])\"\n"
        );
        let got = self.0.curl(url, &fetch)?;
        let mut mails: Vec<Mail> = got.split("\n* ").map(header).collect();
        mails.retain(|m| !m.id.is_empty());
        mails.reverse();
        Ok(mails)
    }

    fn open(&self, id: &str) -> Result<String, String> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("NO_MAIL: no mail {id}"));
        }
        let url = format!("{}/;UID={id}/;SECTION=TEXT", self.0.inbox.imap);
        self.0.curl(&url, "")
    }

    fn send(&self, to: &str, subject: &str, text: &str) -> Result<(), String> {
        self.0.send(to, subject, text)
    }
}

fn header(fetched: &str) -> Mail {
    let id = fetched.split_once("UID ").map_or("", |(_, rest)| {
        rest.split(|c: char| !c.is_ascii_digit())
            .next()
            .unwrap_or_default()
    });
    let field = |name: &str| {
        let found = fetched.lines().find_map(|l| l.strip_prefix(name));
        found.unwrap_or_default().trim().to_owned()
    };
    Mail {
        id: id.to_owned(),
        from: field("From:"),
        subject: field("Subject:"),
        date: field("Date:"),
        read: fetched.contains("\\Seen"),
        ..Mail::default()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn each_send_writes_its_own_draft() {
        let out = Path::new("/d/mail/ada.eml");
        let (a, b) = (super::draft(out, "01"), super::draft(out, "02"));
        assert_eq!(a, Path::new("/d/mail/ada-01.eml"));
        assert_ne!(a, b);
    }
}
