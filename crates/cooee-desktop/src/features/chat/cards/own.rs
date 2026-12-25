use cooee_proto::{Answer, Chart, Choice, Form, Input};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use super::buttons;
use crate::app::Desk;
use crate::features::chat::fields::Field;
use crate::shared::style::{button, color};

impl Desk {
    pub(super) fn choice(
        &self,
        thread: &str,
        item: u64,
        c: &Choice,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let options = c.options.iter().enumerate().map(|(n, o)| {
            let (thread, value) = (thread.to_owned(), o.value.clone());
            button(o.label.clone(), c.recommended.as_ref() == Some(&value), p)
                .id(SharedString::from(format!("choice-{item}-{n}")))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    let choice = value.clone();
                    desk.act(thread.clone(), item, Answer::Choice { choice }, cx);
                }))
        });
        let options: Vec<_> = options.collect();
        let other = c.other.as_ref().map(|label| {
            let field = Field::of(thread, item, "other");
            div()
                .w(px(440.))
                .max_w_full()
                .child(self.field(field, label, false, cx))
        });
        let question = div()
            .max_w_full()
            .px(px(14.))
            .py(px(10.))
            .rounded(px(18.))
            .rounded_bl(px(6.))
            .bg(color(p.card))
            .child(c.question.clone());
        div()
            .w_full()
            .flex()
            .flex_col()
            .flex_none()
            .items_start()
            .gap(px(8.))
            .child(question)
            .child(buttons().children(options))
            .children(other)
            .into_any_element()
    }

    pub(super) fn form(
        &self,
        thread: &str,
        item: u64,
        f: &Form,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let mut frame = self.frame(&f.title);
        for field in &f.fields {
            let at = Field::of(thread, item, &field.name);
            let input = match &field.input {
                Input::Text { placeholder } => self.field(at, placeholder, false, cx),
                Input::Toggle => self.picks(&at, &["yes".to_owned(), "no".to_owned()], cx),
                Input::Picker { options } => self.picks(&at, options, cx),
            };
            let label = div()
                .text_size(px(13.))
                .text_color(color(p.mute))
                .child(field.label.clone());
            frame = frame.child(label).child(input);
        }
        let at = Field::of(thread, item, "");
        let submit = button(f.submit.clone(), true, p)
            .id(SharedString::from(format!("submit-{item}")))
            .on_click(cx.listener(move |desk, _, _, cx| desk.send_field(&at, cx)));
        frame.child(buttons().child(submit)).into_any_element()
    }

    fn picks(&self, field: &Field, options: &[String], cx: &mut Context<Self>) -> AnyElement {
        let typed = self.chat.fields.typed(field);
        let options = options.iter().map(|option| {
            let (field, value) = (field.clone(), option.clone());
            button(option.clone(), typed == option, self.palette)
                .id(SharedString::from(format!("{}-{option}", field.name)))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    let typed = &mut desk.chat.fields.typed;
                    typed.insert(field.clone(), value.clone());
                    cx.notify();
                }))
        });
        buttons().children(options).into_any_element()
    }

    pub(super) fn chart(&self, c: &Chart) -> Div {
        let values = c.series.first().map_or(&[][..], |s| &s.values);
        let max = values.iter().copied().fold(f64::EPSILON, f64::max);
        let bars = c.x.iter().zip(values).map(|(x, v)| {
            #[allow(
                clippy::as_conversions,
                clippy::cast_possible_truncation,
                reason = "clamped chart bar width in 0..=260 points fits f32"
            )]
            let width = ((v / max).clamp(0.0, 1.0) * 260.0) as f32;
            let bar = div().h(px(12.)).w(px(width)).rounded(px(3.));
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .child(div().w(px(80.)).truncate().child(x.clone()))
                .child(bar.bg(color(self.chat_bubble())))
                .child(format!("{v}"))
        });
        self.frame(&c.title).children(bars)
    }
}
