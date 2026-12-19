//! A persona's inbox (#220): its `[mail]` settings, listing, searching and reading mail with its verification code
//! hidden, a catch-all router's kept mail and the IMAP/SMTP backend; [`ask`] answers an agent's `mail` tool.

mod ask;
mod backend;
mod message;
#[cfg(test)]
mod tests;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

pub use ask::{Codes, MailAsk, Outgoing, Search, answer};
pub use backend::open;

/// How many mails a list or a search shows.
pub const LISTED: usize = 10;

/// How many characters a read shows.
pub const SHOWN: usize = 8000;

/// The secret name a hidden verification code is typed under.
pub const CODE: &str = "MAIL_CODE";

const KEPT: usize = 200;

static FILES: Mutex<()> = Mutex::new(());

/// A persona's `[mail]`: off unless `on`; each credential a secret's name, never its value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Inbox {
    /// Switched on.
    pub on: bool,
    /// Its address, `<persona>@<owner's domain>`.
    pub address: String,
    /// The secret a catch-all router signs its POSTs to `/hooks/mail/<persona>` with; empty: read over `imap`.
    pub hook: String,
    /// The IMAP mailbox URL, like `imaps://mail.example.com/INBOX`.
    pub imap: String,
    /// The SMTP URL it sends through, like `smtps://mail.example.com:465`.
    pub smtp: String,
    /// The IMAP and SMTP user.
    pub user: String,
    /// The secret holding that user's password.
    pub password: String,
}

/// One mail, its attachments as text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mail {
    /// Its id in the inbox.
    pub id: String,
    /// Its sender.
    pub from: String,
    /// Its subject.
    pub subject: String,
    /// When it came, as shown.
    pub date: String,
    /// Its text.
    pub text: String,
    /// Its attachments, each `(name, text)`.
    pub attachments: Vec<(String, String)>,
    /// Read already.
    pub read: bool,
}

/// Where a persona's mail is read and sent.
pub trait Backend: Send {
    /// Every mail, newest first.
    fn mails(&self) -> Result<Vec<Mail>, String>;
    /// Mail `id`'s text, marked read.
    fn open(&self, id: &str) -> Result<String, String>;
    /// Sends `text` to `to` under `subject`.
    fn send(&self, to: &str, subject: &str, text: &str) -> Result<(), String>;
}

fn line(m: &Mail) -> String {
    format!(
        "[{}] {} · {} · {}",
        m.id,
        m.date,
        m.from,
        hide(&m.subject).0
    )
}

fn lines<'a>(mails: impl Iterator<Item = &'a Mail>) -> String {
    let shown: Vec<String> = mails.take(LISTED).map(line).collect();
    if shown.is_empty() {
        "no mail".to_owned()
    } else {
        shown.join("\n")
    }
}

/// The unread mails, newest first, one line each.
pub fn list(b: &dyn Backend) -> Result<String, String> {
    Ok(lines(b.mails()?.iter().filter(|m| !m.read)))
}

/// The mails whose sender contains `from` and whose date contains `date`, newest first, one line each.
pub fn search(b: &dyn Backend, from: &str, date: &str) -> Result<String, String> {
    let from = from.to_lowercase();
    let hit = |m: &&Mail| m.from.to_lowercase().contains(&from) && m.date.contains(date);
    Ok(lines(b.mails()?.iter().filter(hit)))
}

/// Mail `id` as text, marked read, and the verification code hidden from it.
pub fn read(b: &dyn Backend, id: &str) -> Result<(String, Option<String>), String> {
    let m = b.mails()?.into_iter().find(|m| m.id == id);
    let m = m.ok_or_else(|| format!("NO_MAIL: no mail {id}"))?;
    let (subject, first) = hide(&m.subject);
    let (body, code) = hide(&b.open(id)?);
    let code = first.or(code);
    let text = format!(
        "From: {}\nSubject: {subject}\nDate: {}\n\n{body}",
        m.from, m.date
    );
    let told = code.as_ref().map_or(String::new(), |_| {
        format!(
            "A verification code was in it: have it typed with secret {CODE}; you never see it.\n\n"
        )
    });
    let all = told + &text;
    if all.chars().nth(SHOWN).is_none() {
        return Ok((all, code));
    }
    let shown: String = all.chars().take(SHOWN - 1).collect();
    Ok((shown + "…", code))
}

fn names_code(line: &str) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
        let w = w.to_ascii_lowercase();
        ["code", "otp", "pin", "passcode", "2fa", "mfa", "token"].contains(&w.as_str())
            || w.starts_with("verif")
    })
}

/// `text` with each 4 to 8 digit run on a line naming a code, or on the next line when that one had none, as `[code]`, and the first one.
#[must_use]
pub fn hide(text: &str) -> (String, Option<String>) {
    let (mut out, mut code, mut after) = (String::new(), None, false);
    for line in text.split_inclusive('\n') {
        let named = names_code(line);
        if !(named || after) {
            out.push_str(line);
            continue;
        }
        let mut hid = false;
        for word in line.split_inclusive(|c: char| !c.is_ascii_alphanumeric()) {
            let run = word.trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
            if (4..=8).contains(&run.len()) && run.bytes().all(|b| b.is_ascii_digit()) {
                code.get_or_insert_with(|| run.to_owned());
                out.push_str("[code]");
                out.push_str(word.get(run.len()..).unwrap_or_default());
                hid = true;
            } else {
                out.push_str(word);
            }
        }
        if named || !line.trim().is_empty() {
            after = named && !hid;
        }
    }
    (out, code)
}

/// Whether `to` is one address and `subject` one line.
pub fn addressed(to: &str, subject: &str) -> Result<(), String> {
    let one = !to.contains(char::is_whitespace) && to.split('@').count() == 2;
    if !one || subject.contains(['\r', '\n']) {
        return Err(format!(
            "BAD_MAIL: send to one address under a one-line subject, not {to:?}"
        ));
    }
    Ok(())
}

pub(crate) fn file(data: &Path, persona: &str) -> PathBuf {
    data.join("mail").join(format!("{persona}.json"))
}

pub(crate) fn load(file: &Path) -> Vec<Mail> {
    let text = fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub(crate) fn save(file: &Path, mails: &[Mail]) -> Result<(), String> {
    let bytes = serde_json::to_vec(mails).map_err(|e| e.to_string())?;
    crate::write_private(file, &bytes).map_err(|e| e.to_string())
}

/// Keeps mail `m` that a catch-all POST brought `persona`, newest first: whether it is new.
pub fn keep(data: &Path, persona: &str, m: Mail) -> Result<bool, String> {
    let _held = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    let file = file(data, persona);
    let mut mails = load(&file);
    if mails.iter().any(|o| o.id == m.id) {
        return Ok(false);
    }
    mails.insert(0, m);
    mails.truncate(KEPT);
    save(&file, &mails).map(|()| true)
}
