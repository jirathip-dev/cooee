mod own;

use cooee_proto::{Asked, ChatCard, Detail, Ending, Failure, Folded};
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::features::chat::approve::reason;
use crate::features::chat::fields::Field;
use crate::features::devices::{self, passkey::Refused};
use crate::shared::card::small;
use crate::shared::icons::icon;
use crate::shared::style::{MONO, button, color, touch_button};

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
        let details = card.details().into_iter().map(|d| match d {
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
            .child(self.answers(thread, (card, ask), cx))
            .children(self.refused(thread, ask.item, cx))
            .into_any_element()
    }

    fn answers(
        &self,
        thread: &str,
        (card, ask): (&ChatCard, &Asked),
        cx: &mut Context<Self>,
    ) -> Div {
        let secret = matches!(card, ChatCard::Secret { .. });
        let item = ask.item;
        let options = ask.options.iter().enumerate().map(|(n, o)| {
            let id = o.id.clone();
            let proof = ask.face_id.contains(&id).then(|| reason(card, ask, o));
            let rejects = o.kind.starts_with("reject") || id == "deny";
            let thread = thread.to_owned();
            let label = o.name.clone();
            let (face, said) = if proof.is_some() {
                let said = format!("{label} with Touch ID");
                (touch_button(label, n == 0, self.palette), said)
            } else {
                (button(label.clone(), n == 0, self.palette), label)
            };
            face.h_auto()
                .min_h(px(36.))
                .max_w_full()
                .py(px(7.))
                .rounded(px(18.))
                .id(SharedString::from(format!("answer-{thread}-{item}-{n}")))
                .aria_label(said)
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
                    let ask = (thread.clone(), item);
                    desk.approve(ask, id.clone(), value, proof.clone(), cx);
                }))
        });
        let going = self.chat.answers.going(thread, item);
        buttons().when(going, |d| d.opacity(0.45)).children(options)
    }

    fn refused(&self, thread: &str, item: u64, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.palette;
        let why = self.chat.answers.refused(thread, item)?;
        let settings = (*why == Refused::NoPasskey).then(|| {
            small("Open Devices", false, p)
                .id(SharedString::from(format!("devices-{thread}-{item}")))
                .on_click(cx.listener(|desk, _, _, cx| desk.show_settings(&devices::PAGE, cx)))
        });
        let said = div()
            .text_size(px(13.))
            .line_height(px(18.))
            .text_color(color(p.red))
            .child(why.to_string());
        Some(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(8.))
                .child(said)
                .children(settings),
        )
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
                        desk.approve((thread, item), option.clone(), None, None, cx);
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
