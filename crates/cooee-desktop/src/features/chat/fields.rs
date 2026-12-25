use std::collections::HashMap;

use cooee_proto::api::Act;
use cooee_proto::{Answer, ChatCard, Form, Input};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use serde::de::IgnoredAny;
use serde_json::{Map, Value};

use crate::app::Desk;
use crate::shared::link::segment;
use crate::shared::style::{MONO, color};
use crate::shared::typing::dots;

const RENAME: &str = "rename";
const TITLE: &str = "title";
const NO_CARD: u64 = 0;
const SIGN_IN: &str = "sign-in";
const PAUSE_MS: u64 = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Field {
    pub(crate) thread: String,
    pub(crate) item: u64,
    pub(crate) name: String,
}

impl Field {
    pub(crate) fn of(thread: &str, item: u64, name: &str) -> Self {
        Self {
            thread: thread.to_owned(),
            item,
            name: name.to_owned(),
        }
    }

    pub(crate) fn rename(thread: &str) -> Self {
        Self::of(thread, NO_CARD, RENAME)
    }

    pub(crate) fn title(thread: &str) -> Self {
        Self::of(thread, NO_CARD, TITLE)
    }

    pub(crate) fn sign_in(provider: &str) -> Self {
        Self::of(provider, NO_CARD, SIGN_IN)
    }
}

#[derive(Default)]
pub(crate) struct Fields {
    pub(crate) typed: HashMap<Field, String>,
    pub(crate) active: Option<Field>,
    lost: Option<u64>,
}

impl Fields {
    pub(crate) fn typed(&self, field: &Field) -> &str {
        self.typed.get(field).map_or("", String::as_str)
    }

    pub(crate) fn forget(&mut self, thread: &str, item: u64) {
        let of = |f: &Field| f.item == item && f.thread == thread;
        self.typed.retain(|f, _| !of(f));
        if self.active.as_ref().is_some_and(of) {
            self.active = None;
        }
    }

    pub(crate) fn leave_title(&mut self) {
        self.active = self.active.take().filter(|f| f.name != TITLE);
    }

    pub(crate) fn leave_sign_in(&mut self) {
        self.typed.retain(|f, _| f.name != SIGN_IN);
        self.active = self.active.take().filter(|f| f.name != SIGN_IN);
    }

    pub(super) fn settle(&mut self, now_ms: u64, waits: impl FnOnce(&Field) -> bool) {
        let gone = |f: &Field| f.item != NO_CARD && !waits(f);
        if self.active.as_ref().is_some_and(gone) {
            self.active = None;
            self.lost = Some(now_ms);
        }
    }

    pub(super) fn still_typing(&mut self, now_ms: u64) -> bool {
        let typing = |at: &u64| now_ms.saturating_sub(*at) < PAUSE_MS;
        self.lost = self.lost.filter(typing).map(|_| now_ms);
        self.lost.is_some()
    }

    pub(super) fn values(&self, thread: &str, item: u64, form: &Form) -> Answer {
        let mut values = Map::new();
        for f in &form.fields {
            let typed = self.typed(&Field::of(thread, item, &f.name));
            let value = match &f.input {
                Input::Toggle => Value::Bool(typed == "yes"),
                _ if typed.trim().is_empty() => continue,
                _ => Value::String(typed.trim().to_owned()),
            };
            values.insert(f.name.clone(), value);
        }
        Answer::Form { values }
    }
}

impl Desk {
    pub(crate) fn field(
        &self,
        field: Field,
        hint: &str,
        secret: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let focused = self.chat.fields.active.as_ref() == Some(&field);
        let typed = self.chat.fields.typed(&field);
        let shown = if secret {
            dots(typed)
        } else {
            typed.to_owned()
        };
        let line = if shown.is_empty() && !focused {
            div().text_color(color(p.mute)).child(hint.to_owned())
        } else if focused {
            div().child(format!("{shown}▏"))
        } else {
            div().child(shown)
        };
        let id = format!("field-{}-{}-{}", field.thread, field.item, field.name);
        let line = if secret { line.font_family(MONO) } else { line };
        div()
            .id(gpui::SharedString::from(id))
            .px(px(11.))
            .py(px(8.))
            .rounded(px(10.))
            .bg(color(p.background))
            .border_1()
            .border_color(color(if focused { p.lead } else { p.edge }))
            .text_size(px(14.))
            .child(line)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.chat.fields.active = Some(field.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn field_key(
        &mut self,
        field: &Field,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) {
        let k = &event.keystroke;
        let typed = self.chat.fields.typed.entry(field.clone()).or_default();
        match k.key.as_str() {
            "escape" => self.chat.fields.active = None,
            "backspace" => {
                typed.pop();
            }
            "v" if k.modifiers.platform => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    typed.push_str(text.trim_end_matches(['\r', '\n']));
                }
            }
            "enter" => self.send_field(field, cx),
            _ if k.modifiers.platform || k.modifiers.control => return,
            _ => match &k.key_char {
                Some(ch) if !ch.chars().any(char::is_control) => typed.push_str(ch),
                _ => return,
            },
        }
        cx.notify();
    }

    pub(super) fn send_field(&mut self, field: &Field, cx: &mut Context<Self>) {
        if [Field::rename, Field::title]
            .map(|of| of(&field.thread))
            .contains(field)
        {
            return self.rename_chat(field, cx);
        }
        if field.name == SIGN_IN {
            return self.send_sign_in(cx);
        }
        let card = self.chat.open.as_ref().and_then(|c| c.card(field.item));
        let answer = match card {
            Some(ChatCard::Choice(_)) => Answer::Other {
                text: self.chat.fields.typed(field).trim().to_owned(),
            },
            Some(ChatCard::Form(f)) => self.chat.fields.values(&field.thread, field.item, f),
            _ => return,
        };
        if !matches!(&answer, Answer::Other { text } if text.is_empty()) {
            self.act(field.thread.clone(), field.item, answer, cx);
        }
    }

    pub(super) fn act(
        &mut self,
        thread: String,
        item: u64,
        answer: Answer,
        cx: &mut Context<Self>,
    ) {
        let path = format!("/threads/{}/act", segment(&thread));
        self.call(
            cx,
            async move |c| {
                c.post_typed::<_, IgnoredAny>(&path, Act { item, answer })
                    .await
            },
            move |desk, _, _| {
                desk.chat.fields.forget(&thread, item);
                desk.error = None;
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_form_sends_what_was_typed_and_leaves_out_what_was_not() {
        let form = json!({ "submit": "Book", "fields": [
            { "name": "when", "label": "When", "input": { "type": "text" } },
            { "name": "note", "label": "Note", "input": { "type": "text" } },
            { "name": "bag", "label": "Bag", "input": { "type": "toggle" } }] });
        let form: Form = serde_json::from_value(form).unwrap();
        let mut fields = Fields::default();
        fields
            .typed
            .insert(Field::of("t", 4, "when"), " 9am ".into());
        fields
            .typed
            .insert(Field::of("t", 5, "note"), "another card's".into());
        let Answer::Form { values } = fields.values("t", 4, &form) else {
            panic!("not a form's answer")
        };
        assert_eq!(
            Value::Object(values),
            json!({ "when": "9am", "bag": false })
        );
    }

    #[test]
    fn a_card_answered_elsewhere_stops_taking_keys_and_none_reach_the_message() {
        let card = Field::of("t", 4, "");
        let mut fields = Fields {
            active: Some(card.clone()),
            ..Fields::default()
        };
        fields.settle(0, |_| true);
        assert!(fields.active.is_some() && !fields.still_typing(1));
        fields.settle(0, |_| false);
        assert!(fields.active.is_none() && fields.still_typing(1900) && fields.still_typing(3800));
        assert!(!fields.still_typing(5800) && !fields.still_typing(5801));
        fields.active = Some(Field::rename("t"));
        fields.settle(0, |_| false);
        fields.leave_title();
        assert!(fields.active.take().is_some());
        fields.active = Some(Field::of("routine-3", 0, "when"));
        fields.settle(0, |_| false);
        assert!(fields.active.take().is_some(), "another feature's field");
        fields.active = Some(Field::title("t"));
        fields.leave_title();
        assert_eq!(fields.active, None);
        let code = Field::sign_in("claude");
        fields.typed.insert(code.clone(), "abc#123".into());
        fields.active = Some(code.clone());
        fields.leave_sign_in();
        assert!(fields.typed(&code).is_empty() && fields.active.is_none());
    }

    #[test]
    fn an_answered_card_forgets_only_its_own_fields() {
        let (mine, other) = (Field::of("t", 4, "a"), Field::of("t", 5, "a"));
        let mut fields = Fields::default();
        fields.typed.insert(mine.clone(), "x".into());
        fields.typed.insert(other.clone(), "y".into());
        fields.active = Some(mine.clone());
        fields.forget("t", 4);
        assert_eq!((fields.typed(&mine), fields.typed(&other)), ("", "y"));
        assert_eq!(fields.active, None);
    }
}
