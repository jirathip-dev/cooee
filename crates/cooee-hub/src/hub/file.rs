use cooee_core::{
    Body, Change, FILE_MAX, SentFile,
    api::{File, FileSend},
};

use super::{Hub, HubError, Upload, lock, now};
use crate::turns::uploads;

fn no(why: impl Into<String>) -> HubError {
    HubError::Refused(why.into())
}

fn pdf_pages(data: &[u8]) -> usize {
    let after = |at: usize| data.get(at + 5..).unwrap_or_default().trim_ascii_start();
    let kinds = data.windows(5).enumerate().filter(|(_, w)| w == b"/Type");
    kinds
        .filter_map(|(at, _)| after(at).strip_prefix(b"/Page"))
        .filter(|rest| !rest.first().is_some_and(u8::is_ascii_alphanumeric))
        .count()
}

fn zipped(data: &[u8], folder: &str) -> usize {
    let listed = data
        .windows(4)
        .enumerate()
        .filter(|(_, w)| w == b"PK\x01\x02");
    let name = |at: usize| {
        let long = data.get(at + 28..at + 30)?;
        let long = usize::from(u16::from_le_bytes([*long.first()?, *long.last()?]));
        std::str::from_utf8(data.get(at + 46..at + 46 + long)?).ok()
    };
    listed
        .filter_map(|(at, _)| name(at)?.strip_prefix(folder))
        .filter(|rest| {
            let n = rest.strip_suffix(".xml").unwrap_or_default();
            !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
        })
        .count()
}

fn parts(name: &str, data: &[u8]) -> Option<u32> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let n = match ext.as_str() {
        "pdf" => pdf_pages(data),
        "xlsx" => zipped(data, "xl/worksheets/sheet"),
        "pptx" => zipped(data, "ppt/slides/slide"),
        _ => 0,
    };
    u32::try_from(n).ok().filter(|n| *n > 0)
}

impl Hub {
    /// Thread `id`'s bot gives the owner a file or a page: kept with the chat's files and shown in it, or in the group chat it answers for.
    #[expect(clippy::missing_errors_doc, reason = "a refusal is the tool's answer")]
    pub fn send_file(&self, (id, token): (&str, &str), f: FileSend) -> Result<String, HubError> {
        let meta = self.token_of(id, token)?;
        let there = Some(f.path.trim()).filter(|p| !p.is_empty());
        let there = there.map(|p| self.file_there(&meta, p)).transpose()?;
        let (to, speaker) = if meta.room.is_empty() {
            (meta.id, String::new())
        } else {
            (meta.room, meta.profile)
        };
        let title = f.title.trim();
        let title = if title.is_empty() { &f.name } else { title };
        let title: String = title.chars().take(120).collect();
        let kept = if let Some(data) = there {
            vec![Upload { name: f.name, data }]
        } else {
            uploads(&[File {
                name: f.name,
                data: f.data,
            }])?
        };
        let Some(file) = kept.first() else {
            return Err(no("no file"));
        };
        if file.data.is_empty() || file.data.len() > FILE_MAX {
            return Err(no("a file is 1 byte to 16 MB"));
        }
        let live = self.live(&to)?;
        let names = self.keep(&to, &kept)?;
        let sent = SentFile {
            name: names.into_iter().next().unwrap_or_default(),
            title: title.clone(),
            size: u64::try_from(file.data.len()).unwrap_or(u64::MAX),
            parts: parts(&file.name, &file.data),
        };
        let mut l = lock(&live);
        let item = l.chat.said(now(), 0, speaker, Body::File(sent));
        l.publish(self, vec![Change::Item(item)])?;
        Ok(format!("The owner sees {title:?} in the chat."))
    }
}

#[cfg(test)]
mod tests {
    use super::parts;

    fn listed(names: &[&str]) -> Vec<u8> {
        let mut zip = b"PK\x03\x04 the files".to_vec();
        for name in names {
            let mut head = [0; 46];
            head[..4].copy_from_slice(b"PK\x01\x02");
            head[28] = u8::try_from(name.len()).unwrap();
            zip.extend(head);
            zip.extend(name.as_bytes());
        }
        zip
    }

    #[test]
    fn a_pdf_and_a_sheet_say_how_long_they_are() {
        let pdf = b"<< /Type /Pages /Count 2 >> << /Type /Page >> <</Type/Page/Parent 1 0 R>>";
        assert_eq!(parts("a.PDF", pdf), Some(2));
        assert_eq!(parts("a.pdf", b"packed away"), None);
        let book = listed(&[
            "xl/workbook.xml",
            "xl/worksheets/sheet1.xml",
            "xl/worksheets/sheet2.xml",
            "xl/worksheets/_rels/sheet1.xml.rels",
        ]);
        assert_eq!(parts("b.xlsx", &book), Some(2));
        let deck = listed(&["ppt/slides/slide1.xml", "ppt/slides/_rels/slide1.xml.rels"]);
        assert_eq!(parts("c.pptx", &deck), Some(1));
        assert_eq!(parts("d.docx", &book), None);
        assert_eq!(parts("b.xlsx", b"PK\x01\x02 cut short"), None);
    }
}
