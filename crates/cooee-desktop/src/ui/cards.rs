//! The chat's typed cards (`chat-card-*`, `chat-cards-more-*`): core's [`ChatCard`] drawn as the design's cards. A
//! card waiting on the owner answers through `/approve` on its target thread (the member's session for room asks,
//! or the open chat otherwise), attaching a typed secret for secret cards and signing a device passkey assertion
//! when an option requires Face ID proof.

use cooee_proto::{Asked, ChartKind, ChatCard};
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use super::Desk;
use super::style::{MONO, color};

impl Desk {
    pub(super) fn card(
        &self,
        i: usize,
        thread: &str,
        card: &ChatCard,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let frame = div()
            .ml(px(40.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(16.))
            .rounded(px(16.))
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge));
        let title = card.ask().map(|a| a.title.clone());
        let body = lines(card)
            .into_iter()
            .filter(|(t, _)| !t.is_empty())
            .map(|(t, font)| {
                let line = div().text_size(px(14.)).child(t);
                match font {
                    Some(f) => line.font_family(f),
                    None => line,
                }
            });
        let frame = frame
            .children(title.map(|t| div().font_weight(FontWeight::BOLD).child(t)))
            .children(body);
        self.card_body(frame, i, thread, card, cx)
            .into_any_element()
    }

    fn card_body(
        &self,
        frame: Div,
        i: usize,
        thread: &str,
        card: &ChatCard,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = self.palette;
        match card {
            ChatCard::Choice(c) => frame.child(buttons(
                c.options.iter().map(|o| {
                    (
                        o.label.clone(),
                        c.recommended.as_deref() == Some(o.value.as_str()),
                    )
                }),
                p,
            )),
            ChatCard::Table(t) => frame.child(
                self.table(
                    &std::iter::once(t.columns.clone())
                        .chain(t.rows.iter().cloned())
                        .collect::<Vec<_>>(),
                ),
            ),
            ChatCard::Chart(c) => frame.child(chart(c, p)),
            ChatCard::Form(f) => frame
                .children(f.fields.iter().map(|field| {
                    div()
                        .text_size(px(14.))
                        .text_color(color(p.mute))
                        .child(field.label.clone())
                }))
                .child(buttons(std::iter::once((f.submit.clone(), true)), p)),
            ChatCard::Secret { ask, .. } => frame
                .children(
                    ask.waits
                        .then(|| self.secret_input(i, thread, ask.item, cx)),
                )
                .child(self.answers(i, thread, ask, true, cx)),
            other => match other.ask() {
                Some(ask) => frame.child(self.answers(i, thread, ask, false, cx)),
                None => frame,
            },
        }
    }

    fn secret_input(
        &self,
        i: usize,
        thread: &str,
        item: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let key = (thread.to_owned(), item);
        let focused = self.active_secret.as_ref() == Some(&key);
        let value = self.secrets.get(&key).map_or("", String::as_str);
        let shown = if value.is_empty() && !focused {
            div()
                .text_color(color(p.mute))
                .child("Click here and type the secret value")
        } else {
            let masked = "•".repeat(value.chars().count());
            let display = if focused {
                format!("{masked}▏")
            } else {
                masked
            };
            div().font_family(MONO).child(display)
        };
        div()
            .id(gpui::SharedString::from(format!("secret-{i}-{item}")))
            .px(px(12.))
            .py(px(10.))
            .rounded(px(10.))
            .bg(color(p.background))
            .border_1()
            .border_color(color(if focused { p.lead } else { p.edge }))
            .text_size(px(14.))
            .child(shown)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.active_secret = Some(key.clone());
                cx.notify();
            }))
            .into_any_element()
    }

    /// An owner card's buttons, or its settled line.
    fn answers(
        &self,
        i: usize,
        thread: &str,
        ask: &Asked,
        is_secret: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        if !ask.waits {
            let tone = if ask.failed { p.red } else { p.mute };
            let line = ask
                .status
                .clone()
                .or_else(|| ask.picked.clone())
                .unwrap_or_default();
            return div()
                .text_size(px(13.))
                .text_color(color(tone))
                .child(line)
                .into_any_element();
        }
        let item = ask.item;
        let target = thread.to_owned();
        let options = ask.options.iter().enumerate().map(|(n, o)| {
            let id = o.id.clone();
            let face = ask.face_id.contains(&id);
            let rejects = o.kind.starts_with("reject") || id == "deny";
            let label = if face {
                format!("{} · Face ID", o.name)
            } else {
                o.name.clone()
            };
            let picked = id.clone();
            let thread_for_click = target.clone();
            button(label, n == 0, p)
                .id(gpui::SharedString::from(format!("card-{i}-{n}")))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    let value = if is_secret && !rejects {
                        let key = (thread_for_click.clone(), item);
                        let typed = desk.secrets.get(&key).cloned().unwrap_or_default();
                        if typed.is_empty() {
                            desk.active_secret = Some(key);
                            desk.error = Some("Enter the secret value before approving.".into());
                            cx.notify();
                            return;
                        }
                        Some(typed)
                    } else {
                        None
                    };
                    desk.approve(
                        thread_for_click.clone(),
                        item,
                        picked.clone(),
                        value,
                        face,
                        cx,
                    );
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .children(options)
            .into_any_element()
    }
}

fn button(label: String, lead: bool, p: crate::model::theme::Palette) -> Div {
    let d = div()
        .px(px(14.))
        .py(px(8.))
        .rounded(px(10.))
        .border_1()
        .border_color(color(p.edge))
        .text_size(px(14.))
        .child(label);
    if lead {
        d.bg(color(p.lead)).text_color(color(0xff_ffff))
    } else {
        d
    }
}

fn buttons(options: impl Iterator<Item = (String, bool)>, p: crate::model::theme::Palette) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .children(options.map(|(label, lead)| button(label, lead, p)))
}

/// A chart as bars: each x label's first series value against the largest (a line or pie draws the same here).
fn chart(c: &cooee_proto::Chart, p: crate::model::theme::Palette) -> Div {
    let values: Vec<f64> = c.series.first().map_or_default(|s| s.values.clone());
    let max = values
        .iter()
        .copied()
        .fold(0.0_f64, f64::max)
        .max(f64::EPSILON);
    let kind = match c.chart {
        ChartKind::Bar => "bar",
        ChartKind::Line => "line",
        ChartKind::Pie => "pie",
    };
    let bars = c.x.iter().zip(&values).map(|(x, v)| {
        #[allow(
            clippy::as_conversions,
            clippy::cast_possible_truncation,
            reason = "clamped chart bar width in 0..=320 points fits f32"
        )]
        let width = ((v / max).clamp(0.0, 1.0) * 320.0) as f32;
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .text_size(px(13.))
            .child(div().w(px(80.)).child(x.clone()))
            .child(
                div()
                    .h(px(12.))
                    .w(px(width))
                    .rounded(px(3.))
                    .bg(color(p.lead)),
            )
            .child(format!("{v}"))
    });
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(12.))
                .text_color(color(p.mute))
                .child(kind),
        )
        .children(bars)
}

/// A card's text lines, each with its font when it isn't the body's.
fn lines(card: &ChatCard) -> Vec<(String, Option<&'static str>)> {
    match card {
        ChatCard::Prose { markdown } => vec![(markdown.clone(), None)],
        ChatCard::Choice(c) => vec![(c.question.clone(), None)],
        ChatCard::Table(t) => vec![(t.title.clone(), None)],
        ChatCard::Chart(c) => vec![(c.title.clone(), None)],
        ChatCard::Form(f) => vec![(f.title.clone(), None)],
        ChatCard::Approval {
            subject,
            folder,
            why,
            ..
        } => vec![
            (subject.clone(), Some(MONO)),
            (folder.clone().unwrap_or_default(), None),
            (why.clone().unwrap_or_default(), None),
        ],
        ChatCard::Run {
            command,
            folder,
            why,
            paths,
            ..
        } => vec![
            (why.clone().unwrap_or_default(), None),
            (command.clone(), Some(MONO)),
            (folder.clone().unwrap_or_default(), None),
            (paths.join(", "), None),
        ],
        ChatCard::Secret { name, .. } => vec![
            (name.clone(), Some(MONO)),
            ("Sent to the plugin only, never to the agent.".into(), None),
        ],
        ChatCard::Config { diff, .. } => vec![(diff.clone(), Some(MONO))],
        ChatCard::Proposal { detail, .. } | ChatCard::Thread { detail, .. } => {
            vec![(detail.clone(), None)]
        }
    }
}
