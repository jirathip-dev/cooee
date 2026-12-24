use super::{Desk, Mode};
use gpui::{App, Context, KeyDownEvent, Keystroke};

impl Desk {
    pub(in crate::ui) fn search_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let k = &event.keystroke;
        let command = k.modifiers.platform;
        if command && matches!(k.key.as_str(), "k" | "f") {
            let scope = if k.key == "f" {
                self.search
                    .visit
                    .as_ref()
                    .map(|v| v.hit.thread.clone())
                    .or_else(|| self.chat.as_ref().map(|c| c.thread.clone()))
            } else {
                None
            };
            self.reveal_search(scope, cx);
            return true;
        }
        if self.search.mode == Mode::Hidden {
            return false;
        }
        if self.search.visit.is_some() {
            if k.key == "escape" {
                self.leave_hit(cx);
            }
            return true;
        }
        let selected = self.search.mode == Mode::Selected;
        let next = if selected {
            String::new()
        } else {
            self.search.query.clone()
        };
        match k.key.as_str() {
            "escape" => self.dismiss_search(cx),
            "enter" => self.choose_result(cx),
            "up" | "down" => {
                let len = self.names().len() + self.search.hits.len();
                if len > 0 {
                    let i = self.search.index;
                    self.search.index = if k.key == "up" {
                        (i + len - 1) % len
                    } else {
                        (i + 1) % len
                    };
                    self.search.list.scroll_to_item(self.search.index);
                }
            }
            "a" if command => self.search.mode = Mode::Selected,
            "left" | "right" | "end" => self.search.mode = Mode::Editing,
            _ => {
                let Some(next) = typed_query(k, next, cx) else {
                    return true;
                };
                self.search.mode = Mode::Editing;
                self.search.edit(next);
            }
        }
        cx.notify();
        true
    }

    fn choose_result(&mut self, cx: &mut Context<Self>) {
        let i = self.search.index;
        let names = self.names();
        if let Some(row) = names.get(i) {
            self.open(row.thread.clone(), cx);
        } else if let Some(hit) = self.search.hits.get(i.saturating_sub(names.len())).cloned() {
            self.goto_hit(hit, cx);
        }
    }
}

fn typed_query(k: &Keystroke, mut next: String, cx: &App) -> Option<String> {
    let command = k.modifiers.platform;
    match k.key.as_str() {
        "backspace" | "delete" => {
            next.pop();
        }
        "v" if command => {
            let text = cx.read_from_clipboard().and_then(|a| a.text())?;
            next.push_str(&text.replace(['\n', '\r'], " "));
        }
        _ if command || k.modifiers.control => return None,
        _ => match &k.key_char {
            Some(ch) if !ch.chars().any(char::is_control) => next.push_str(ch),
            _ => return None,
        },
    }
    Some(next)
}
