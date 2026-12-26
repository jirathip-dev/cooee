use std::{fs, path::PathBuf};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use cooee_proto::{FILE_MAX, api::FileSend};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Own;

fn send_file() -> Value {
    json!({
        "name": "send_file",
        "description": "Give the owner a file or a page in this chat; they open it beside the chat and can share it. Give path for a file you made or can read: a PDF, image, document or sheet, at most 16 MB. Give html for a page: one whole document with its styles and images (as data: URLs) inside it, because a page runs no script and loads nothing from the internet. Make it read well at 400 points wide. To change a page, send it again with the same title.",
        "inputSchema": { "type": "object", "properties": {
            "path": { "type": "string", "description": "the file" },
            "html": { "type": "string", "description": "the page, instead of path" },
            "title": { "type": "string", "description": "the name the owner sees, like Friday plan; a page needs one" }
        } }
    })
}

pub(crate) const SEND_FILE: Own = Own("send_file", send_file, "/mcp/agent/file", "");

#[derive(Deserialize)]
struct Ask {
    #[serde(default)]
    path: String,
    #[serde(default)]
    html: String,
    #[serde(default)]
    title: String,
}

fn found(path: &str) -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match (path.strip_prefix("~/"), home) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => PathBuf::from(path),
    }
}

fn data(path: &str) -> Result<Vec<u8>, String> {
    let said = |e: std::io::Error| format!("{path}: {e}");
    let path = found(path);
    let about = fs::metadata(&path).map_err(said)?;
    if !about.is_file() {
        return Err(format!("{} isn't a file", path.display()));
    }
    if !usize::try_from(about.len()).is_ok_and(|n| n <= FILE_MAX) {
        return Err(format!("{} is over 16 MB", path.display()));
    }
    fs::read(&path).map_err(said)
}

pub(crate) fn read(args: Value, away: bool) -> Result<Value, String> {
    let ask: Ask = serde_json::from_value(args).map_err(|e| format!("send_file: {e}"))?;
    let (name, bytes) = match (ask.path.as_str(), ask.html.is_empty()) {
        ("", false) if ask.title.trim().is_empty() => {
            return Err("give the page a title".to_owned());
        }
        ("", false) => ("page.html".to_owned(), ask.html.into_bytes()),
        ("", true) | (_, false) => return Err("give path or html, one of them".to_owned()),
        (path, true) => {
            let name = found(path);
            let name = name.file_name().unwrap_or_default().to_string_lossy();
            let name = name.into_owned();
            if away {
                let there = FileSend {
                    name,
                    title: ask.title,
                    path: path.to_owned(),
                    ..FileSend::default()
                };
                return serde_json::to_value(there).map_err(|e| e.to_string());
            }
            (name, data(path)?)
        }
    };
    let send = FileSend {
        name,
        title: ask.title,
        data: STANDARD.encode(bytes),
        path: String::new(),
    };
    serde_json::to_value(send).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_or_a_readable_file_is_sent_and_nothing_else() {
        let page = read(json!({ "html": "<p>hi", "title": "Plan" }), false).unwrap();
        assert_eq!(
            page,
            json!({ "name": "page.html", "title": "Plan", "data": "PHA+aGk=" })
        );
        let dir = std::env::temp_dir().join(format!("cooee-send-file-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("costs.csv");
        fs::write(&path, "a,b").unwrap();
        let file = read(json!({ "path": path }), false).unwrap();
        assert_eq!(
            file,
            json!({ "name": "costs.csv", "title": "", "data": "YSxi" })
        );
        let there = read(json!({ "path": "~/costs.csv" }), true).unwrap();
        assert_eq!(
            there,
            json!({ "name": "costs.csv", "title": "", "data": "", "path": "~/costs.csv" })
        );
        let refused = [
            (json!({}), "give path or html"),
            (
                json!({ "path": path, "html": "<p>", "title": "x" }),
                "one of them",
            ),
            (json!({ "html": "<p>" }), "a title"),
            (json!({ "path": dir }), "isn't a file"),
            (json!({ "path": dir.join("gone.pdf") }), "gone.pdf"),
        ];
        for (ask, why) in refused {
            let said = read(ask, false).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
        let big = fs::File::create(dir.join("big.bin")).unwrap();
        big.set_len((16 << 20) + 1).unwrap();
        assert!(
            read(json!({ "path": dir.join("big.bin") }), false)
                .unwrap_err()
                .contains("over 16 MB")
        );
        fs::remove_dir_all(&dir).unwrap();
    }
}
