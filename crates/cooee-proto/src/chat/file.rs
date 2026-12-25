use serde::{Deserialize, Serialize};

/// The most a bot may send in one file, in bytes.
pub const FILE_MAX: usize = 16 << 20;

/// A file in a chat: one a bot sent, a page it made, or one the owner attached.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentFile {
    /// Its stored name, for `/threads/{id}/files/{name}`.
    pub name: String,
    /// What the owner sees.
    pub title: String,
    /// Its size in bytes; 0 when it isn't known.
    #[serde(default)]
    pub size: u64,
    /// How many pages, sheets or slides it has, when that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parts: Option<u32>,
}

/// What an app does with a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Page,
    Pdf,
    Image,
    Text,
    Office,
    Other,
}

fn ending(name: &str) -> String {
    let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext);
    ext.to_ascii_lowercase()
}

impl FileKind {
    /// The kind of the file named `name`.
    #[must_use]
    pub fn of(name: &str) -> Self {
        match ending(name).as_str() {
            "html" | "htm" => Self::Page,
            "pdf" => Self::Pdf,
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" | "avif" => Self::Image,
            "txt" | "md" | "csv" | "json" | "log" | "toml" | "yaml" | "yml" | "xml" => Self::Text,
            "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" | "rtf" | "pages" | "numbers"
            | "key" => Self::Office,
            _ => Self::Other,
        }
    }
}

fn many(n: u32, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn weight(bytes: u64) -> String {
    let tenths = |unit: u64| (bytes * 10 + unit / 2) / unit;
    match bytes {
        ..1_000 => format!("{bytes} bytes"),
        1_000..999_500 => format!("{} KB", (bytes + 500) / 1_000),
        _ => match tenths(1_000_000) {
            t if t % 10 == 0 => format!("{} MB", t / 10),
            t => format!("{}.{} MB", t / 10, t % 10),
        },
    }
}

impl SentFile {
    /// The owner's own file, from its stored name `<time>-<n>-<name>` or the name it is sent with.
    #[must_use]
    pub fn own(name: &str) -> Self {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        let mut parts = name.splitn(3, '-');
        let title = match (parts.next(), parts.next(), parts.next()) {
            (Some(at), Some(n), Some(rest)) if at.len() > 9 && digits(at) && digits(n) => rest,
            _ => name,
        };
        Self {
            name: name.to_owned(),
            title: title.to_owned(),
            ..Self::default()
        }
    }

    /// What an app does with it.
    #[must_use]
    pub fn kind(&self) -> FileKind {
        FileKind::of(&self.name)
    }

    /// The word on its icon: `Page`, or its ending like `PDF`.
    #[must_use]
    pub fn badge(&self) -> String {
        match ending(&self.name) {
            _ if self.kind() == FileKind::Page => "Page".to_owned(),
            ext if ext.is_empty() || ext.len() > 5 => "FILE".to_owned(),
            ext => ext.to_uppercase(),
        }
    }

    /// The line under its title: `2 pages · 84 KB`. Empty when nothing is known.
    #[must_use]
    pub fn about(&self) -> String {
        let unit = match ending(&self.name).as_str() {
            "xlsx" => "sheet",
            "pptx" => "slide",
            _ => "page",
        };
        let parts = self.parts.map(|n| many(n, unit));
        let size = (self.size > 0).then(|| weight(self.size));
        let said: Vec<String> = parts.into_iter().chain(size).collect();
        said.join(" · ")
    }

    /// The line under its title once open: `Page from Writer`.
    #[must_use]
    pub fn from(&self, sender: &str) -> String {
        let what = if self.kind() == FileKind::Page {
            "Page"
        } else {
            "File"
        };
        if sender.is_empty() {
            what.to_owned()
        } else {
            format!("{what} from {sender}")
        }
    }

    /// The name it is shared or saved with: its title, with its ending.
    #[must_use]
    pub fn save_as(&self) -> String {
        let plain: String = self
            .title
            .chars()
            .map(|c| {
                if "/\\:".contains(c) || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        let plain = plain.trim().trim_start_matches('.');
        let end = plain.floor_char_boundary(180);
        let plain = plain.get(..end).unwrap_or(plain);
        let plain = if plain.is_empty() { "File" } else { plain };
        match ending(&self.name) {
            ext if ext.is_empty() || ending(plain) == ext => plain.to_owned(),
            ext => format!("{plain}.{ext}"),
        }
    }
}

const SEAL: &str = concat!(
    "<!doctype html><meta charset=\"utf-8\">",
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; ",
    "media-src data:; font-src data:; style-src 'unsafe-inline'; form-action 'none'; base-uri 'none'\">",
    "<meta http-equiv=\"x-dns-prefetch-control\" content=\"off\">",
    "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">",
);

/// A bot's page as an app shows it: it runs no script and loads nothing from the internet.
#[must_use]
pub fn sealed_page(html: &str) -> String {
    format!("{SEAL}{html}")
}

/// A text file as a page an app shows: its own characters, in lines that wrap.
#[must_use]
pub fn text_page(text: &str) -> String {
    let safe = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    sealed_page(&format!(
        "<style>body{{margin:24px;font:13px/1.5 ui-monospace,Menlo,monospace;white-space:pre-wrap;overflow-wrap:anywhere}}</style>{safe}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(name: &str, title: &str, size: u64, parts: Option<u32>) -> SentFile {
        SentFile {
            name: name.to_owned(),
            title: title.to_owned(),
            size,
            parts,
        }
    }

    #[test]
    fn a_file_says_what_it_is_in_the_owners_words() {
        let pdf = sent("1-0-a.pdf", "Friday plan for Sam.pdf", 84_210, Some(2));
        assert_eq!(
            (pdf.badge(), pdf.about()),
            ("PDF".into(), "2 pages · 84 KB".into())
        );
        assert_eq!(pdf.from("Chief"), "File from Chief");
        let sheet = sent("1-0-b.xlsx", "Trip costs.xlsx", 22_000, Some(1));
        assert_eq!(
            (sheet.badge(), sheet.about()),
            ("XLSX".into(), "1 sheet · 22 KB".into())
        );
        let page = sent("1-0-c.html", "Friday plan", 900, None);
        assert_eq!(
            (page.badge(), page.about()),
            ("Page".into(), "900 bytes".into())
        );
        assert_eq!(page.from("Writer"), "Page from Writer");
        assert_eq!(sent("x", "x", 0, None).about(), "");
        assert_eq!(sent("x", "x", 0, None).badge(), "FILE");
        for (bytes, said) in [
            (999_499, "999 KB"),
            (999_500, "1 MB"),
            (1_250_000, "1.3 MB"),
        ] {
            assert_eq!(weight(bytes), said);
        }
    }

    #[test]
    fn the_owners_file_loses_its_stored_prefix() {
        assert_eq!(
            SentFile::own("1798178881000-0-trip-1.pdf").title,
            "trip-1.pdf"
        );
        assert_eq!(
            SentFile::own("2026-12-notes.txt").title,
            "2026-12-notes.txt"
        );
        assert_eq!(SentFile::own("a.pdf").title, "a.pdf");
    }

    #[test]
    fn a_shared_file_keeps_its_ending_and_stays_one_name() {
        let as_ = |name, title| sent(name, title, 0, None).save_as();
        assert_eq!(as_("1-0-c.html", "Friday plan"), "Friday plan.html");
        assert_eq!(as_("1-0-a.pdf", "Plan.PDF"), "Plan.PDF");
        assert_eq!(as_("1-0-a.pdf", "../../etc"), "-..-etc.pdf");
        assert_eq!(as_("1-0-a.pdf", " "), "File.pdf");
        assert!(as_("1-0-a.pdf", &"ก".repeat(120)).len() < 190);
    }

    #[test]
    fn a_page_is_sealed_before_any_of_its_own_words() {
        let page = sealed_page("<html><head><script src=\"https://x.example\">");
        let policy = page.find("default-src 'none'").unwrap();
        assert!(policy < page.find("<html>").unwrap());
        assert!(page.starts_with("<!doctype html>") && !page.contains("script-src"));
    }
}
