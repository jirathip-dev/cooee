use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Place, Request, approve::PATHS, place::at_home, reach::said, script::script};
use crate::{
    action::{Action, Kind, Op},
    chat::short,
};

const RUNS_IN: [&str; 5] = ["cwd", "workdir", "dir", "directory", "root"];

fn settled(path: &str, at: &Path) -> PathBuf {
    let path = at_home(path);
    at.join(path)
}

fn one_file(shown: &str, paths: &[String], at: &Path) -> bool {
    let target = settled(shown, at);
    !paths.is_empty() && paths.iter().all(|p| settled(p, at) == target)
}

fn runs_there(request: &Request, at: &Path) -> bool {
    let mut folders = RUNS_IN.iter().filter_map(|key| request.input(key));
    folders.all(|f| f.is_null() || f.as_str().is_some_and(|f| at == settled(f, at)))
}

fn names(command: &str, path: &str, at: &Path) -> bool {
    let path = settled(path, at);
    let words = said(&script(command).text).concat();
    let strays = words.iter().any(|w| w == "cd" || w == "pushd");
    let is = |word: &String| {
        let sure = word.starts_with('/') || !strays && !word.starts_with(['~', '$']);
        sure && settled(word, at) == path
    };
    at == path || words.iter().any(is)
}

fn plain(value: &Value) -> bool {
    let list = value.as_array();
    value.is_string() || list.is_some_and(|l| l.iter().all(Value::is_string))
}

fn known(kind: Kind, key: &str, value: &Value) -> bool {
    let aside = matches!(key, "description" | "justification" | "reason");
    aside
        || PATHS.contains(&key) && plain(value)
        || RUNS_IN.contains(&key) && value.is_string()
        || match kind {
            Kind::Run => match key {
                "command" | "cmd" => value.is_string() || value.is_array(),
                "args" => value.is_array(),
                key => matches!(key, "timeout" | "timeout_ms"),
            },
            Kind::Read => matches!(key, "offset" | "limit" | "pages"),
            Kind::Edit => matches!(key, "content" | "old_string" | "new_string" | "replace_all"),
            Kind::Fetch => matches!(key, "url" | "prompt"),
            Kind::Search | Kind::Tool | Kind::Other => false,
        }
}

fn all_known(request: &Request, kind: Kind) -> bool {
    let twice = request.input("command").is_some() && request.input("cmd").is_some();
    let read = |input: &Value| match input {
        Value::Null => true,
        Value::Object(o) => o.iter().all(|(k, v)| v.is_null() || known(kind, k, v)),
        _ => false,
    };
    !twice && request.raw_input.as_ref().is_none_or(read)
}

/// A request in one line, for a notification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    /// What it does, to what and where: `Run cargo test in ~/code`.
    pub line: String,
    /// The line says all it asks for, so it can be answered without opening the chat.
    #[serde(default)]
    pub whole: bool,
}

impl Brief {
    pub(super) fn of(a: &Action, request: &Request, paths: &[String], space: &Place) -> Self {
        let subject = a.subject.as_str();
        let op = request.op();
        let moves = op == Some(Op::Move);
        let verb = match a.kind {
            Kind::Read => "Read",
            Kind::Edit if op == Some(Op::Delete) => "Delete",
            Kind::Edit if moves => "Move",
            Kind::Edit => "Change",
            Kind::Run => "Run",
            Kind::Search => "Search",
            Kind::Fetch => "Open",
            Kind::Tool => "Use",
            Kind::Other => {
                return Self {
                    line: subject.to_owned(),
                    whole: false,
                };
            }
        };
        let titled = subject == request.title;
        let colon = if titled && a.kind != Kind::Run {
            ":"
        } else {
            ""
        };
        let at = a.place(&space.folder);
        let rooted = subject.starts_with(['/', '~', '$']);
        let place = match a.kind {
            Kind::Fetch | Kind::Tool | Kind::Other => None,
            Kind::Read | Kind::Edit | Kind::Search if rooted => None,
            _ if space.scratch && at == space.folder => Some("its own folder".to_owned()),
            _ => Some(short(&at.display().to_string())),
        };
        let place = place.map_or_default(|p| format!(" in {p}"));
        let said = match a.kind {
            Kind::Read | Kind::Edit => !moves && one_file(subject, paths, &at),
            Kind::Run => {
                request.command().as_deref() == Some(subject)
                    && paths.iter().all(|p| names(subject, p, &at))
            }
            Kind::Fetch => {
                let url = request.input("url").and_then(Value::as_str);
                subject.contains("://") && url == Some(subject) && paths.is_empty()
            }
            Kind::Search | Kind::Tool | Kind::Other => false,
        };
        let there = runs_there(request, &at) && all_known(request, a.kind);
        Self {
            whole: said && there && !request.widens(a.kind),
            line: format!("{verb}{colon} {subject}{place}"),
        }
    }
}
