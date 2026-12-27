use std::path::PathBuf;

use serde_json::Value;

use super::{place::at_home, programs::installed};
use crate::action::{Action, Call, Kind, Op};

pub(super) const PATHS: [&str; 21] = [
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
    "workdir",
    "root",
];

const WIDER: [&str; 8] = [
    "permissions",
    "additionalPermissions",
    "additional_permissions",
    "networkApprovalContext",
    "sandbox_permissions",
    "sandboxPermissions",
    "with_escalated_permissions",
    "dangerouslyDisableSandbox",
];

const AS_GIVEN: &str = "use_default";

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

    pub(super) fn paths(&self, kind: Kind) -> Vec<String> {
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

    pub(super) fn input(&self, key: &str) -> Option<&Value> {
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

    /// `a` with the command its input runs as the subject of a run, where its title puts it in other words, and the folder its input runs it in, where `a` names none.
    #[must_use]
    pub fn real(&self, a: Action) -> Action {
        if a.kind != Kind::Run {
            return a;
        }
        let named = |key: &&str| self.input(key).and_then(Value::as_str);
        let mut named = ["cwd", "workdir"].iter().filter_map(named);
        let here = named.find(|f| !f.is_empty()).map(str::to_owned);
        Action {
            subject: self.command().unwrap_or(a.subject),
            folder: a.folder.or(here),
            ..a
        }
    }

    /// Whether it asks for more than the agent's sandbox gives: files, the network, a page or no sandbox at all.
    #[must_use]
    pub fn widens(&self, kind: Kind) -> bool {
        let given = |key: &&str| {
            self.input(key).is_some_and(|value| match value {
                Value::Null | Value::Bool(false) => false,
                Value::Object(o) => !o.is_empty(),
                value => value != AS_GIVEN,
            })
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
        self.op() == Some(Op::Delete)
    }

    pub(super) fn op(&self) -> Option<Op> {
        match self.kind.as_deref() {
            Some("delete") => Some(Op::Delete),
            Some("move") => Some(Op::Move),
            _ => None,
        }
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
