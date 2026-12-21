use std::sync::OnceLock;

use serde::Deserialize;

/// A URL cooee may call: `https://…`, or `http://` on localhost only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct HttpsUrl(pub(super) String);

impl TryFrom<String> for HttpsUrl {
    type Error = String;

    fn try_from(url: String) -> Result<Self, String> {
        let host = |rest: &str| {
            let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
            rest.get(..end).unwrap_or_default().to_owned()
        };
        let ok = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
            (Some(rest), _) => !host(rest).is_empty(),
            (_, Some(rest)) => {
                let h = host(rest);
                let h = h.rsplit_once(':').map_or(h.as_str(), |(h, _)| h);
                ["localhost", "127.0.0.1", "[::1]"].contains(&h)
            }
            _ => false,
        };
        if ok && !url.contains(char::is_whitespace) {
            Ok(Self(url))
        } else {
            Err(format!(
                "{url:?} isn't an https URL (plain http on localhost only)"
            ))
        }
    }
}

impl HttpsUrl {
    /// It, as written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A registry name: lowercase letters, digits, `-` and `_`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name(String);

impl TryFrom<&str> for Name {
    type Error = String;

    fn try_from(n: &str) -> Result<Self, String> {
        let ok = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_';
        if n.is_empty() || n.len() > 40 || !n.bytes().all(ok) || n == crate::mcp::COOEE {
            return Err(format!(
                "{n:?} must be lowercase letters, digits, - and _ (and not {})",
                crate::mcp::COOEE
            ));
        }
        Ok(Self(n.to_owned()))
    }
}

impl Name {
    /// It.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A day, as an entry's `reviewed` (a TOML date).
pub type Date = toml::value::Date;

/// One reviewed catalogue entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its file's name, and its `[[mcp]]` name.
    pub name: Name,
    /// What the phone shows.
    pub label: String,
    /// Who runs the server.
    pub publisher: String,
    /// Where its calls go.
    pub target: Target,
    /// How it signs in.
    pub auth: Auth,
    /// Its tools as read, write and never.
    pub tools: Tools,
    /// One reviewed sentence: what goes to the publisher.
    pub leaves: String,
    /// When a maintainer last connected to it and compared its tools.
    pub reviewed: Date,
}

/// Where an entry's calls go.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "each names where its calls go")]
pub enum Target {
    Url { url: HttpsUrl, transport: Transport },
    Builtin { builtin: Builtin, url: HttpsUrl },
}

/// The built-in connectors (#497 slice F): read-only, with no write call in their code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[expect(missing_docs, reason = "each names its service")]
pub enum Builtin {
    Gmail,
    GoogleCalendar,
}

impl Builtin {
    /// What its sign-in URL adds: Google answers a refresh token only to an offline, consented sign-in.
    #[must_use]
    pub(crate) const fn authorize_extra(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Gmail | Self::GoogleCalendar => {
                &[("access_type", "offline"), ("prompt", "consent")]
            }
        }
    }
}

/// An MCP transport over HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names its transport")]
pub enum Transport {
    Http,
    Sse,
}

/// How a connector signs in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
#[expect(missing_docs, reason = "each names its sign-in")]
pub enum Auth {
    None,
    Token {
        header: String,
        #[serde(default)]
        prefix: String,
        help: String,
    },
    #[serde(rename = "oauth")]
    OAuth {
        #[serde(default)]
        issuer: Option<HttpsUrl>,
        scopes: Vec<String>,
        client: Client,
    },
}

/// Whose sign-in client an OAuth entry uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
#[expect(missing_docs, reason = "each names whose client it is")]
pub enum Client {
    Registered,
    Owner,
}

/// An entry's tools: a tool in no list is a write.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawTools")]
pub struct Tools {
    /// They run.
    pub read: Vec<String>,
    /// They ask first.
    pub write: Vec<String>,
    /// They are not offered.
    pub never: Vec<String>,
}

/// What a tool is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "each names its class")]
pub enum Class {
    Read,
    Write,
    Never,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTools {
    #[serde(default)]
    read: Vec<String>,
    #[serde(default)]
    write: Vec<String>,
    #[serde(default)]
    never: Vec<String>,
}

impl TryFrom<RawTools> for Tools {
    type Error = String;

    fn try_from(t: RawTools) -> Result<Self, String> {
        let all: Vec<&String> = t.read.iter().chain(&t.write).chain(&t.never).collect();
        if let Some(twice) = all
            .iter()
            .enumerate()
            .find_map(|(i, n)| all.iter().take(i).any(|o| o == n).then_some(n))
        {
            return Err(format!("tool {twice:?} is in two lists"));
        }
        Ok(Self {
            read: t.read,
            write: t.write,
            never: t.never,
        })
    }
}

impl Tools {
    /// What `tool` is: a tool in no list is a write.
    #[must_use]
    pub(crate) fn class(&self, tool: &str) -> Class {
        let has = |l: &[String]| l.iter().any(|t| t == tool);
        if has(&self.never) {
            Class::Never
        } else if has(&self.read) {
            Class::Read
        } else {
            Class::Write
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    label: String,
    publisher: String,
    url: HttpsUrl,
    #[serde(default)]
    transport: Option<Transport>,
    #[serde(default)]
    builtin: Option<Builtin>,
    leaves: String,
    reviewed: toml::value::Datetime,
    auth: Auth,
    #[serde(default)]
    tools: Tools,
}

/// Parses entry `name` from its file's `text`.
pub fn parse(name: &str, text: &str) -> Result<Entry, String> {
    let name = Name::try_from(name).map_err(|e| format!("connectors/{name}.toml: {e}"))?;
    let at = |e: String| format!("connectors/{}.toml: {e}", name.as_str());
    let raw: Raw = toml::from_str(text).map_err(|e| at(e.to_string()))?;
    let toml::value::Datetime {
        date: Some(reviewed),
        time: None,
        offset: None,
    } = raw.reviewed
    else {
        return Err(at("`reviewed` is a date, as 2026-11-17".to_owned()));
    };
    let target = match (raw.transport, raw.builtin) {
        (Some(transport), None) => Target::Url {
            url: raw.url,
            transport,
        },
        (None, Some(builtin)) => Target::Builtin {
            builtin,
            url: raw.url,
        },
        _ => {
            return Err(at(
                "an entry has one of `transport` and `builtin`".to_owned()
            ));
        }
    };
    Ok(Entry {
        name,
        label: raw.label,
        publisher: raw.publisher,
        target,
        auth: raw.auth,
        tools: raw.tools,
        leaves: raw.leaves,
        reviewed,
    })
}

pub(super) const FILES: &[(&str, &str)] = &[
    ("github", include_str!("../../../../connectors/github.toml")),
    ("gmail", include_str!("../../../../connectors/gmail.toml")),
    (
        "google-calendar",
        include_str!("../../../../connectors/google-calendar.toml"),
    ),
    ("linear", include_str!("../../../../connectors/linear.toml")),
    ("notion", include_str!("../../../../connectors/notion.toml")),
];

/// The reviewed catalogue: every embedded entry that parses (a test parses them all).
#[must_use]
pub fn catalogue() -> &'static [Entry] {
    static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
    ALL.get_or_init(|| FILES.iter().filter_map(|(n, t)| parse(n, t).ok()).collect())
}

/// Catalogue entry `name`.
#[must_use]
pub fn entry(name: &str) -> Option<&'static Entry> {
    catalogue().iter().find(|e| e.name.as_str() == name)
}
