use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use cooee_proto::{FileKind, SentFile, sealed_page};
use cooee_viewer::Content;

const TICK: Duration = Duration::from_millis(50);
const TICKS: u32 = 400;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    pub(crate) saved: PathBuf,
    pub(crate) content: Option<Content>,
}

#[cfg(target_os = "macos")]
pub(crate) fn folder() -> PathBuf {
    std::env::temp_dir().join("cooee-files")
}

fn text_page(text: &str) -> String {
    let safe = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    sealed_page(&format!(
        "<style>body{{margin:24px;font:13px/1.5 ui-monospace,Menlo,monospace;white-space:pre-wrap;overflow-wrap:anywhere}}</style>{safe}"
    ))
}

fn converted(file: &Path, into: &Path) -> io::Result<Option<Content>> {
    fs::create_dir_all(into)?;
    let mut run = Command::new("/usr/bin/qlmanage")
        .args(["-p", "-o"])
        .args([into, file])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let ended = (0..TICKS).any(|_| {
        std::thread::sleep(TICK);
        !matches!(run.try_wait(), Ok(None))
    });
    if !ended {
        run.kill()?;
        run.wait()?;
    }
    let made = fs::read_dir(into)?.next().transpose()?;
    let made = made.map_or_default(|m| m.path());
    let page = made.join("Preview.html");
    Ok(page.is_file().then_some(Content::File {
        path: page,
        folder: made,
        scripts: true,
    }))
}

pub(crate) fn ready(root: &Path, file: &SentFile, bytes: &[u8]) -> io::Result<Ready> {
    let folder = root.join(&file.name);
    fs::create_dir_all(&folder)?;
    let saved = folder.join(file.save_as());
    cooee_base::write_private(&saved, bytes)?;
    let text = || String::from_utf8_lossy(bytes);
    let content = match file.kind() {
        FileKind::Page => Some(Content::Page(sealed_page(&text()))),
        FileKind::Text if file.badge() != "CSV" => Some(Content::Page(text_page(&text()))),
        FileKind::Pdf | FileKind::Image => Some(Content::File {
            path: saved.clone(),
            folder,
            scripts: false,
        }),
        FileKind::Text | FileKind::Office => {
            converted(&saved, &folder.join("shown")).unwrap_or_default()
        }
        FileKind::Other => None,
    };
    Ok(Ready { saved, content })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, title: &str) -> SentFile {
        SentFile {
            name: name.to_owned(),
            title: title.to_owned(),
            ..SentFile::default()
        }
    }

    #[test]
    fn a_file_is_saved_under_its_title_and_shown_by_its_kind() {
        let root = std::env::temp_dir().join(format!("cooee-ready-{}", std::process::id()));
        let show =
            |name: &str, bytes: &[u8]| ready(&root, &file(name, "Friday plan"), bytes).unwrap();
        let page = show("1-0-a.html", b"<p>hi");
        assert!(page.saved.ends_with("1-0-a.html/Friday plan.html"));
        assert_eq!(
            fs::read(&page.saved).unwrap(),
            b"<p>hi",
            "shared as the bot wrote it"
        );
        assert!(matches!(page.content, Some(Content::Page(p)) if p.contains("default-src 'none'")));
        let text = show("1-0-b.md", b"<script>1 & 2");
        assert!(
            matches!(text.content, Some(Content::Page(p)) if p.ends_with("&lt;script&gt;1 &amp; 2"))
        );
        let pdf = show("1-0-c.pdf", b"%PDF");
        let Some(Content::File { path, scripts, .. }) = pdf.content else {
            panic!("no file");
        };
        assert_eq!((path, scripts), (pdf.saved, false));
        assert_eq!(show("1-0-d.zip", b"PK").content, None);
        fs::remove_dir_all(&root).unwrap();
    }
}
