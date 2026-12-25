use gpui::{App, Keystroke};

pub(crate) fn dots(secret: &str) -> String {
    "•".repeat(secret.chars().count())
}

pub(crate) fn typed(k: &Keystroke, mut text: String, lines: bool, cx: &App) -> Option<String> {
    let command = k.modifiers.platform;
    match k.key.as_str() {
        "backspace" | "delete" => {
            text.pop();
        }
        "v" if command => {
            let pasted = cx.read_from_clipboard().and_then(|a| a.text())?;
            text.push_str(&if lines {
                pasted.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                pasted.replace(['\n', '\r'], " ")
            });
        }
        _ if command || k.modifiers.control => return None,
        _ => match &k.key_char {
            Some(ch) if !ch.chars().any(char::is_control) => text.push_str(ch),
            _ => return None,
        },
    }
    Some(text)
}
