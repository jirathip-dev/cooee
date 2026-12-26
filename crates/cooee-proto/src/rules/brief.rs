use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Request, approve::PATHS, place::at_home, reach::said, script::script};
use crate::{
    action::{Action, Kind},
    chat::short,
};

const RUNS_IN: [&str; 5] = ["cwd", "workdir", "dir", "directory", "root"];

fn settled(path: &str, at: Option<&Path>) -> PathBuf {
    let path = at_home(path);
    at.map_or_else(|| path.clone(), |at| at.join(&path))
}

fn one_file(shown: &str, paths: &[String], at: Option<&Path>) -> bool {
    let target = settled(shown, at);
    !paths.is_empty() && paths.iter().all(|p| settled(p, at) == target)
}

fn runs_there(request: &Request, at: Option<&Path>) -> bool {
    let mut folders = RUNS_IN.iter().filter_map(|key| request.input(key));
    folders.all(|f| {
        f.is_null()
            || f.as_str()
                .is_some_and(|f| at == Some(settled(f, at).as_path()))
    })
}

fn names(command: &str, path: &str, at: Option<&Path>) -> bool {
    let path = settled(path, at);
    let words = said(&script(command).text).concat();
    let strays = words.iter().any(|w| w == "cd" || w == "pushd");
    let is = |word: &String| {
        let sure = word.starts_with('/') || !strays && !word.starts_with(['~', '$']);
        sure && settled(word, at) == path
    };
    at == Some(path.as_path()) || words.iter().any(is)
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
    pub(super) fn of(
        a: &Action,
        request: &Request,
        paths: &[String],
        folder: Option<&Path>,
    ) -> Self {
        let subject = a.subject.as_str();
        let moves = request.kind.as_deref() == Some("move");
        let verb = match a.kind {
            Kind::Read => "Read",
            Kind::Edit if request.deletes() => "Delete",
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
        let at = match (folder, a.folder.as_deref()) {
            (Some(f), Some(own)) => Some(f.join(own)),
            (f, own) => own.map(Into::into).or_else(|| f.map(Path::to_path_buf)),
        };
        let rooted = subject.starts_with(['/', '~', '$']);
        let place = match a.kind {
            Kind::Fetch | Kind::Tool | Kind::Other => None,
            Kind::Read | Kind::Edit | Kind::Search if rooted => None,
            _ => Some(at.as_ref().map_or_else(
                || "its own folder".to_owned(),
                |at| short(&at.display().to_string()),
            )),
        };
        let place = place.map_or_default(|p| format!(" in {p}"));
        let said = match a.kind {
            Kind::Read | Kind::Edit => !moves && one_file(subject, paths, at.as_deref()),
            Kind::Run => {
                request.command().as_deref() == Some(subject)
                    && paths.iter().all(|p| names(subject, p, at.as_deref()))
            }
            Kind::Fetch => {
                let url = request.input("url").and_then(Value::as_str);
                subject.contains("://") && url == Some(subject) && paths.is_empty()
            }
            Kind::Search | Kind::Tool | Kind::Other => false,
        };
        let there = runs_there(request, at.as_deref()) && all_known(request, a.kind);
        Self {
            whole: said && there && !request.widens(a.kind),
            line: format!("{verb}{colon} {subject}{place}"),
        }
    }
}
