//! The RFC 5322 message a persona's mail is sent as: CRLF line ends, a `Date` and a `Message-ID`, a UTF-8 body and
//! a subject that isn't ASCII encoded as RFC 2047 words.

use base64::{Engine as _, engine::general_purpose::STANDARD as B64};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Time `at` (Unix ms) as an RFC 5322 date in UTC, like `19 Dec 2026 13:47 +0000`.
fn date(at: u64) -> String {
    let local = crate::routines::local(at, 0);
    let mut parts = local.split([' ', '-']);
    let (y, mo, d, t) = (parts.next(), parts.next(), parts.next(), parts.next());
    let month = mo
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)))
        .unwrap_or(&"Jan");
    let day = d.map_or(1, |d| d.parse::<u8>().unwrap_or(1));
    format!(
        "{day} {month} {} {} +0000",
        y.unwrap_or("1970"),
        t.unwrap_or("00:00")
    )
}

/// `s` on one header line: no CR or LF to start another header with.
fn one_line(s: &str) -> String {
    s.replace(['\r', '\n'], " ")
}

/// `subject` as header text: as is when ASCII, else RFC 2047 `B` words of at most 75 characters each.
fn subject(subject: &str) -> String {
    let subject = one_line(subject);
    if subject.is_ascii() {
        return subject;
    }
    let mut words = Vec::new();
    let mut chunk = String::new();
    for c in subject.chars() {
        if chunk.len() + c.len_utf8() > 45 {
            words.push(std::mem::take(&mut chunk));
        }
        chunk.push(c);
    }
    words.push(chunk);
    let words: Vec<String> = words
        .iter()
        .map(|w| format!("=?UTF-8?B?{}?=", B64.encode(w)))
        .collect();
    words.join("\r\n ")
}

/// The message `from` sends `to` about `subject` with `text`, at `now` (Unix ms) under the unique `id`.
pub(super) fn message(
    (from, to): (&str, &str),
    (title, text): (&str, &str),
    (now, id): (u64, &str),
) -> String {
    let from = one_line(from);
    let host = from
        .rsplit_once('@')
        .map_or("cooee.local", |(_, h)| h.trim_end_matches('>'));
    let body = text.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.replace('\n', "\r\n");
    format!(
        "Date: {}\r\nMessage-ID: <{id}@{host}>\r\nFrom: {from}\r\nTo: {}\r\nSubject: {}\r\nMIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n{body}\r\n",
        date(now),
        one_line(to),
        subject(title)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: u64 = 1_797_688_020_000;

    #[test]
    fn a_message_has_crlf_lines_a_date_and_an_id_and_no_injected_header() {
        let m = message(
            ("ada@example.com", "bob@example.com"),
            ("Hi\r\nBcc: eve@evil.example", "one\ntwo\r\nthree"),
            (AT, "abc"),
        );
        assert!(
            m.starts_with("Date: 19 Dec 2026 13:47 +0000\r\nMessage-ID: <abc@example.com>\r\n"),
            "{m}"
        );
        assert!(
            m.contains("\r\nSubject: Hi  Bcc: eve@evil.example\r\n"),
            "{m}"
        );
        assert!(m.ends_with("\r\n\r\none\r\ntwo\r\nthree\r\n"), "{m}");
        assert!(!m.replace("\r\n", "").contains('\n'), "no bare LF");
    }

    #[test]
    fn a_subject_that_isnt_ascii_is_encoded_in_short_words() {
        assert_eq!(subject("Café"), "=?UTF-8?B?Q2Fmw6k=?=");
        let long = subject(&"é".repeat(40));
        assert!(long.lines().all(|l| l.trim().len() <= 75), "{long}");
        let back: String = long
            .split("\r\n ")
            .map(|w| {
                let b = w.trim_start_matches("=?UTF-8?B?").trim_end_matches("?=");
                String::from_utf8(B64.decode(b).unwrap()).unwrap()
            })
            .collect();
        assert_eq!(back, "é".repeat(40));
    }
}
