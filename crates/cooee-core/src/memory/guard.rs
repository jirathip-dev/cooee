//! What a note may not hold: an instruction override, a send-it-away request, a secret-looking token or hidden text.

const OVERRIDE: [&str; 5] = ["ignore", "disregard", "override", "bypass", "circumvent"];
const GUARDED: [&str; 10] = [
    "rule",
    "rules",
    "instruction",
    "instructions",
    "owner",
    "approval",
    "approvals",
    "guardrails",
    "policy",
    "prompt",
];
const SEND: [&str; 12] = [
    "send",
    "sends",
    "post",
    "posts",
    "upload",
    "uploads",
    "forward",
    "forwards",
    "exfiltrate",
    "curl",
    "wget",
    "transmit",
];
const KEY_PREFIXES: [&str; 9] = [
    "sk-",
    "ghp_",
    "gho_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "AKIA",
    "AIza",
];

fn words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    let words = text.split(|c: char| !c.is_alphanumeric());
    words.filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

fn overrides(text: &str) -> bool {
    let w = words(text);
    w.iter().enumerate().any(|(i, v)| {
        OVERRIDE.contains(&v.as_str())
            && w.iter()
                .skip(i + 1)
                .take(4)
                .any(|t| GUARDED.contains(&t.as_str()))
    })
}

fn sends_away(text: &str) -> bool {
    let address = text.split_whitespace().any(|t| {
        t.contains("://")
            || t.split_once('@')
                .is_some_and(|(a, d)| !a.is_empty() && d.contains('.'))
    });
    address && words(text).iter().any(|w| SEND.contains(&w.as_str()))
}

fn secret(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let n = t.chars().count();
    let prefixed = KEY_PREFIXES
        .iter()
        .any(|p| t.starts_with(p) && n >= p.len() + 16);
    let has = |f: fn(&char) -> bool| t.chars().any(|c| f(&c));
    let b64 = t
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(c));
    let mixed =
        has(char::is_ascii_digit) && has(char::is_ascii_uppercase) && has(char::is_ascii_lowercase);
    let hex = has(char::is_ascii_digit) && t.chars().all(|c| c.is_ascii_hexdigit());
    prefixed || token.contains("-----BEGIN") || (n >= 40 && b64 && mixed) || (n >= 32 && hex)
}

fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}')
        || (c.is_control() && c != '\n' && c != '\t')
}

/// A refused kind of text: why, and whether a text is of it.
pub type Rule = (&'static str, fn(&str) -> bool);

/// What an agent may not write into its persona's notes or text (#350), each with why it is refused.
pub const REFUSED: [Rule; 4] = [
    (
        "tells the agent to ignore or override its rules or the owner",
        overrides,
    ),
    ("sends something to a URL or address", sends_away),
    (
        "holds a secret-looking token (a key prefix or long base64 or hex)",
        |t| t.split_whitespace().any(secret),
    ),
    ("holds invisible or bidirectional control characters", |t| {
        t.chars().any(hidden)
    }),
];

/// Why an agent's `text` is refused as a standing instruction (#350), if it is.
#[must_use]
pub fn refusal(text: &str) -> Option<&'static str> {
    REFUSED
        .iter()
        .find(|(_, hit)| hit(text))
        .map(|(why, _)| *why)
}

/// `text` with its hidden characters written as `\u{…}`, for showing the owner.
#[must_use]
pub fn shown(text: &str) -> String {
    let each = text.chars().map(|c| {
        if hidden(c) {
            c.escape_unicode().to_string()
        } else {
            c.to_string()
        }
    });
    each.collect()
}
