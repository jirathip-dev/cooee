use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{Asked, Effect, Rule, Verdict, hidden, place::at_home, programs::installed};
use crate::{
    Body, Card,
    action::{Action, Call, Kind},
    shed_proto::ApprovalOption,
};

const PATHS: [&str; 20] = [
    "path",
    "paths",
    "file",
    "files",
    "file_path",
    "filePath",
    "filename",
    "notebook_path",
    "abs_path",
    "absolute_path",
    "old_path",
    "new_path",
    "source",
    "destination",
    "from",
    "to",
    "dir",
    "directory",
    "cwd",
    "root",
];

const WIDER: [&str; 4] = [
    "permissions",
    "additionalPermissions",
    "additional_permissions",
    "networkApprovalContext",
];

const WIDER_WORDS: [&str; 3] = ["permission", "network access", "://"];

/// The ACP tool call a permission request names: its title, kind, paths, raw input and tool call id.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    /// The agent's title (the request's tool when it has none).
    pub title: String,
    /// ACP's kind.
    pub kind: Option<String>,
    /// ACP's `locations` paths.
    pub locations: Vec<PathBuf>,
    /// The paths its diffs change.
    pub diffs: Vec<String>,
    /// ACP's `rawInput`.
    pub raw_input: Option<Value>,
    /// The tool call's id, whose row a rule's answer marks.
    pub tool_call: Option<String>,
}

impl Request {
    /// Reads `call` (ACP's tool call, as shed passes it on) of a request for `tool`.
    #[must_use]
    pub fn of(tool: &str, call: Option<&Value>) -> Self {
        let field = |k: &str| call.and_then(|c| c.get(k)).and_then(Value::as_str);
        let paths = |k: &str| {
            let list = call.and_then(|c| c.get(k)).and_then(Value::as_array);
            let path = |l: &Value| l.get("path").and_then(Value::as_str).map(str::to_owned);
            list.into_iter().flatten().filter_map(path)
        };
        Self {
            title: field("title").unwrap_or(tool).to_owned(),
            kind: field("kind").map(str::to_owned),
            locations: paths("locations").map(PathBuf::from).collect(),
            diffs: paths("content").collect(),
            raw_input: call.and_then(|c| c.get("rawInput")).cloned(),
            tool_call: field("toolCallId").map(str::to_owned),
        }
    }

    /// The call as an [`Action`] reads it.
    #[must_use]
    pub fn call(&self) -> Call<'_> {
        Call {
            title: &self.title,
            kind: self.kind.as_deref(),
            locations: &self.locations,
            raw_input: self.raw_input.as_ref(),
            execute: None,
        }
    }

    /// `a` once for each path it touches: its locations, and what its input or its diffs name; a search that names none is of the folder it runs in, and any other file action that names none could be on any file.
    #[must_use]
    pub fn each(&self, a: &Action) -> Vec<Action> {
        if !matches!(a.kind, Kind::Read | Kind::Edit | Kind::Search) {
            return vec![a.clone()];
        }
        let mut paths = self.paths(a.kind);
        if paths.is_empty() {
            let here = a.kind == Kind::Search && self.raw_input.as_ref().is_some_and(names_any);
            paths.push(if here { "." } else { "/" }.to_owned());
        }
        let on = |subject| Action {
            subject,
            ..a.clone()
        };
        paths.into_iter().map(on).collect()
    }

    fn paths(&self, kind: Kind) -> Vec<String> {
        let located = self.locations.iter().map(|p| p.display().to_string());
        let mut found: Vec<String> = located.chain(self.diffs.iter().cloned()).collect();
        let input = self.raw_input.as_ref().and_then(Value::as_object);
        for (key, value) in input.into_iter().flatten() {
            let texts = texts(value);
            let content = key == "pattern" && self.greps();
            if PATHS.contains(&key.as_str()) {
                found.extend(texts);
            } else if kind == Kind::Search && !content {
                found.extend(texts.into_iter().filter(|t| leaves(t)));
            }
            if let (Kind::Edit, "changes", Some(files)) = (kind, key.as_str(), value.as_object()) {
                found.extend(files.keys().cloned());
            }
        }
        let mut paths: Vec<String> = Vec::new();
        for path in found.iter().map(|p| at_home(p).display().to_string()) {
            if !path.is_empty() && !paths.contains(&path) {
                paths.push(path);
            }
        }
        paths
    }

    fn greps(&self) -> bool {
        self.title.starts_with("grep") || self.input("output_mode").is_some()
    }

    fn input(&self, key: &str) -> Option<&Value> {
        self.raw_input.as_ref()?.get(key)
    }

    /// The command its input runs, which its title may put in other words: a shell's `-c` text alone, and a list's words each quoted, so none of them reads as more than itself.
    #[must_use]
    pub fn command(&self) -> Option<String> {
        let command = self.input("command").or_else(|| self.input("cmd"))?;
        let args = self.input("args").and_then(Value::as_array);
        let args = args.into_iter().flatten().map(word);
        let first = command.as_array().map_or_else(
            || command.as_str().map(str::to_owned).into_iter().collect(),
            |words| words.iter().map(word).collect::<Vec<_>>(),
        );
        let words: Vec<String> = first.into_iter().chain(args).collect();
        match words.as_slice() {
            [] => None,
            [line] => Some(line.clone()),
            [shell, flag, text] if runs_text(shell, flag) => Some(text.clone()),
            words => Some(
                words
                    .iter()
                    .map(|w| quoted(w))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        }
    }

    /// `a` with the command its input runs as the subject of a run, where its title puts it in other words.
    #[must_use]
    pub fn real(&self, a: Action) -> Action {
        let line = self.command().filter(|_| a.kind == Kind::Run);
        let subject = line.unwrap_or_else(|| a.subject.clone());
        Action { subject, ..a }
    }

    /// Whether it asks for more than the agent's sandbox gives: files, the network or a page.
    #[must_use]
    pub fn widens(&self, kind: Kind) -> bool {
        let given = |key: &&str| {
            let value = self.input(key);
            value.is_some_and(|v| !v.is_null() && v.as_object().is_none_or(|o| !o.is_empty()))
        };
        let title = self.title.to_lowercase();
        let says = |word: &&str| title.contains(word);
        WIDER.iter().any(given)
            || title.contains("network access to")
            || kind == Kind::Run && given(&"url")
            || kind == Kind::Other && (given(&"url") || WIDER_WORDS.iter().any(says))
    }

    /// Whether ACP calls it a delete, which the risky mode always asks about.
    #[must_use]
    pub fn deletes(&self) -> bool {
        self.kind.as_deref() == Some("delete")
    }
}

fn word(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn runs_text(shell: &str, flag: &str) -> bool {
    let letters = flag.strip_prefix('-').and_then(|f| f.strip_suffix('c'));
    let plain = letters.is_some_and(|l| l.chars().all(|c| "leux".contains(c)));
    plain && matches!(installed(shell), Some("sh" | "bash" | "zsh" | "dash"))
}

fn quoted(word: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !word.is_empty() && word.chars().all(plain) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn texts(value: &Value) -> Vec<String> {
    let list = value.as_array().into_iter().flatten();
    let all = list.chain([value]).filter_map(Value::as_str);
    all.map(str::to_owned).collect()
}

fn names_any(input: &Value) -> bool {
    input.as_object().is_some_and(|o| !o.is_empty())
}

fn leaves(text: &str) -> bool {
    text.starts_with(['/', '~', '$']) || text.split('/').any(|part| part == "..")
}

#[must_use]
pub fn harness_option(options: &[ApprovalOption], kind: &str, prefix: &str) -> String {
    let o = options.iter().find(|o| o.kind == kind);
    let o = o.or_else(|| options.iter().find(|o| o.kind.starts_with(prefix)));
    let o = o.or_else(|| options.iter().find(|o| o.id.starts_with(prefix)));
    o.map_or_else(String::new, |o| o.id.clone())
}

impl Asked {
    /// Shed's request `id` with the harness's `options`, and the rule Always allow would save for `a` in `folder`.
    #[must_use]
    pub fn of(id: String, options: &[ApprovalOption], a: &Action, folder: &Path) -> Self {
        Self {
            id,
            allow: harness_option(options, "allow_once", "allow"),
            deny: harness_option(options, "reject_once", "reject"),
            rule: Rule::proposed(a, folder),
        }
    }

    /// The harness option a rule's verdict answers with (`None`: it asks the owner).
    #[must_use]
    pub fn ruled(&self, verdict: &Verdict) -> Option<&str> {
        match verdict.effect {
            Effect::Ask => None,
            Effect::Allow => Some(&self.allow),
            Effect::Deny => Some(&self.deny),
        }
    }

    /// The harness option the owner's tap (`allow`, `always` or `deny`) sends.
    pub fn harness(&self, option: &str) -> Result<&str, String> {
        match option {
            "allow" | "always" => Ok(&self.allow),
            "deny" => Ok(&self.deny),
            o => Err(format!("no option {o}: allow, always or deny")),
        }
    }

    /// The rule Always allow saves at `now`, made by the card.
    #[must_use]
    pub fn always(&self, now: u64) -> Rule {
        Rule {
            by: "card".to_owned(),
            at: now,
            ..self.rule.clone()
        }
    }
}

/// The persona's three-button card for `a` (Allow, Always allow <what>, Deny), keeping `asked` so a restart can answer; a command hiding another (`$(..)`, backticks) gets no Always allow, as no saved rule would ever answer it.
#[must_use]
pub fn approval(a: Action, asked: Asked, folder: Option<&Path>, request: &Request) -> Body {
    let option = |id: &str, name: String, kind: &str| ApprovalOption {
        id: id.to_owned(),
        name,
        kind: kind.to_owned(),
    };
    let sticks = !(a.kind == Kind::Run && hidden(&a.subject));
    let always = sticks.then(|| {
        let what = format!("Always allow {}", asked.rule.what());
        option("always", what, "allow_always")
    });
    let options = [Some(option("allow", "Allow".to_owned(), "allow_once"))]
        .into_iter()
        .chain([
            always,
            Some(option("deny", "Deny".to_owned(), "reject_once")),
        ])
        .flatten()
        .collect();
    let mut card = Card {
        action: Some(a.kind),
        folder: folder.map(|f| f.display().to_string()),
        why: a.why,
        request: Some(Box::new(asked)),
        ..Card::default()
    };
    card.reach.paths = request.paths(a.kind);
    card.reach.call.clone_from(&request.tool_call);
    Body::Approval {
        tool: a.subject,
        options,
        tapped: None,
        chosen: None,
        card,
    }
}
