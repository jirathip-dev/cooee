mod own;

use cooee_proto::{Asked, ChatCard, Ending, Failure, Folded};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::features::chat::fields::Field;
use crate::shared::icons::icon;
use crate::shared::style::{MONO, button, color};

#[derive(Debug, PartialEq, Eq)]
enum Detail {
    Say(String),
    Code(String),
}

impl Desk {
    pub(super) fn card(
        &self,
        thread: &str,
        item: u64,
        card: &ChatCard,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match card {
            ChatCard::Choice(c) => self.choice(thread, item, c, cx),
            ChatCard::Form(f) => self.form(thread, item, f, cx),
            ChatCard::Chart(c) => self.chart(c).into_any_element(),
            _ => match card.ask() {
                Some(ask) => self.asks(thread, card, ask, cx),
                None => div().into_any_element(),
            },
        }
    }

    fn frame(&self, title: &str) -> Div {
        let title = (!title.is_empty()).then(|| {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned())
        });
        div()
            .w(px(440.))
            .max_w_full()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(10.))
            .p(px(14.))
            .rounded(px(18.))
            .bg(color(self.palette.card))
            .children(title)
    }

    fn asks(
        &self,
        thread: &str,
        card: &ChatCard,
        ask: &Asked,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let secret = matches!(card, ChatCard::Secret { .. });
        let details = details(card).into_iter().map(|d| match d {
            Detail::Say(text) => div()
                .text_size(px(14.))
                .text_color(color(p.mute))
                .child(text),
            Detail::Code(text) => div()
                .px(px(11.))
                .py(px(9.))
                .rounded(px(10.))
                .bg(color(p.background))
                .font_family(MONO)
                .text_size(px(12.5))
                .line_height(px(19.))
                .child(text),
        });
        let input = secret.then(|| {
            let field = Field::of(thread, ask.item, "");
            self.field(field, "Click here and type the secret", true, cx)
        });
        self.frame(&ask.title)
            .children(details)
            .children(input)
            .child(self.answers(thread, ask, secret, cx))
            .into_any_element()
    }

    fn answers(&self, thread: &str, ask: &Asked, secret: bool, cx: &mut Context<Self>) -> Div {
        let item = ask.item;
        let options = ask.options.iter().enumerate().map(|(n, o)| {
            let id = o.id.clone();
            let face = ask.face_id.contains(&id);
            let rejects = o.kind.starts_with("reject") || id == "deny";
            let thread = thread.to_owned();
            button(o.name.clone(), n == 0, self.palette)
                .id(SharedString::from(format!("answer-{thread}-{item}-{n}")))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    let field = Field::of(&thread, item, "");
                    let typed = desk.chat.fields.typed(&field).to_owned();
                    let sends = secret && !rejects;
                    if sends && typed.is_empty() {
                        desk.chat.fields.active = Some(field);
                        desk.error = Some("Type the secret before you approve.".into());
                        return cx.notify();
                    }
                    let value = sends.then_some(typed);
                    desk.approve(thread.clone(), item, id.clone(), value, face, cx);
                }))
        });
        buttons().children(options)
    }

    pub(super) fn folded(&self, line: &Folded) -> AnyElement {
        let p = self.palette;
        let (mark, tone) = match line.ending {
            Ending::Done => ("check", p.mute),
            Ending::Denied => ("close", p.mute),
            Ending::Failed => ("close", p.red),
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(5.))
            .text_size(px(14.))
            .text_color(color(tone))
            .child(icon(mark, 17., tone))
            .child(div().min_w_0().truncate().child(line.text.clone()))
            .into_any_element()
    }

    pub(super) fn failed(&self, failure: &Failure, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let small = |label: String, strong| {
            button(label, strong, p)
                .h(px(30.))
                .px(px(13.))
                .text_size(px(13.))
        };
        let retry = small("Retry".to_owned(), true)
            .id("retry-turn")
            .on_click(cx.listener(|desk, _, _, cx| desk.post("retry", (), cx)));
        let others = failure.accounts.iter().enumerate().map(|(n, o)| {
            let (item, option) = (failure.item, o.id.clone());
            small(format!("Use {}", o.name), false)
                .id(("use-account", n))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    let thread = desk.chat.open.as_ref().map(|c| c.thread.clone());
                    if let Some((thread, item)) = thread.zip(item) {
                        desk.approve(thread, item, option.clone(), None, false, cx);
                    }
                }))
        });
        let said = div()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Couldn’t reply."),
            )
            .child(failure.why.clone());
        div()
            .max_w_full()
            .self_start()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .px(px(14.))
            .py(px(10.))
            .rounded(px(18.))
            .bg(color(p.card))
            .child(said)
            .child(buttons().child(retry).children(others))
            .into_any_element()
    }
}

fn buttons() -> Div {
    div().flex().flex_wrap().gap(px(8.))
}

fn details(card: &ChatCard) -> Vec<Detail> {
    let say = |text: &Option<String>| text.clone().map(Detail::Say);
    let place = |folder: &Option<String>| folder.as_ref().map(|f| Detail::Say(format!("In {f}")));
    let touches = |paths: &[String]| {
        (!paths.is_empty()).then(|| Detail::Say(format!("Touches {}", paths.join(", "))))
    };
    let code = |text: &str| (!text.is_empty()).then(|| Detail::Code(text.to_owned()));
    let all = match card {
        ChatCard::Approval {
            persona,
            folder,
            why,
            paths,
            outside,
            detail,
            ..
        } => vec![
            persona
                .as_ref()
                .map(|p| Detail::Say(p.sentence.clone()))
                .or_else(|| say(why)),
            code(detail.as_deref().unwrap_or_default()),
            place(folder),
            touches(paths),
            outside.then(|| Detail::Say("This is outside its own space.".to_owned())),
        ],
        ChatCard::Run {
            command,
            folder,
            why,
            paths,
            ..
        } => vec![say(why), code(command), place(folder), touches(paths)],
        ChatCard::Secret { name, .. } => vec![
            code(name),
            Some(Detail::Say(
                "It goes to the app only, never to the bot.".to_owned(),
            )),
        ],
        ChatCard::Config { diff, .. } => vec![code(diff)],
        ChatCard::Proposal { detail, .. } | ChatCard::Thread { detail, .. } => {
            vec![(!detail.is_empty()).then(|| Detail::Say(detail.clone()))]
        }
        _ => Vec::new(),
    };
    all.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_ask_says_why_then_shows_the_command() {
        let card: ChatCard = serde_json::from_value(json!({ "kind": "approval", "item": 3,
            "title": "Use your Mini?", "options": [], "waits": true, "subject": "Use your Mini?",
            "why": "It needs a file.", "detail": "ls ~/Travel" }))
        .unwrap();
        let shown = [
            Detail::Say("It needs a file.".into()),
            Detail::Code("ls ~/Travel".into()),
        ];
        assert_eq!(details(&card), shown);
    }
}
