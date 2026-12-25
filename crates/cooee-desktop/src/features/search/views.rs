use super::{Desk, Mode, Phase};
use crate::app::now_ms;
use crate::features::home::state::Row;
use crate::shared::lane::ago;
use crate::shared::style::{bird, color, faded, round};
use cooee_ffi::client::search::MessageHit;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, StyledText, div, px,
};

impl Desk {
    pub(crate) fn search_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        round("", p.card, p.edge)
            .id("search-launcher")
            .tab_stop(true)
            .cursor_pointer()
            .aria_label("Search chats (⌘K)")
            .child(lens(p.foreground))
            .on_click(cx.listener(|d, _, _, cx| {
                if d.search.mode == Mode::Hidden {
                    d.reveal_search(None, cx);
                } else {
                    d.dismiss_search(cx);
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn result_heading(&self, row: &Row, hit: Option<&MessageHit>) -> Div {
        let time = hit.map_or_else(|| row.time.clone(), |m| ago(m.at, now_ms()));
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(row.name.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(color(self.palette.mute))
                    .child(time),
            )
    }

    pub(crate) fn search_field(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.search.mode == Mode::Hidden {
            return None;
        }
        let p = self.palette;
        let s = &self.search;
        let prompt = s
            .scope
            .as_ref()
            .and_then(|id| self.sidebar.rows.iter().find(|r| &r.thread == id))
            .map_or_else(|| "Search".to_owned(), |r| format!("Find in {}", r.name));
        let field = div()
            .min_w_0()
            .flex_1()
            .truncate()
            .text_size(px(15.))
            .when(s.mode == Mode::Selected, |d| {
                d.bg(faded(p.foreground, 0.12))
            })
            .text_color(color(if s.query.is_empty() {
                p.mute
            } else {
                p.foreground
            }))
            .child(if s.query.is_empty() {
                prompt.clone()
            } else {
                format!("{}▏", s.query)
            });
        let clear = (!s.query.is_empty()).then(|| self.clear_button(cx));
        Some(
            div()
                .id("search-field")
                .mx(px(12.))
                .mb(px(10.))
                .h(px(40.))
                .flex_none()
                .flex()
                .min_w_0()
                .items_center()
                .rounded_full()
                .gap(px(10.))
                .bg(color(p.card))
                .pl(px(14.))
                .pr(px(6.))
                .aria_label(prompt)
                .child(lens(p.mute))
                .child(field)
                .children(clear)
                .on_click(cx.listener(|desk, _, _, cx| {
                    if desk.search.visit.is_some() {
                        desk.leave_hit(cx);
                    }
                    desk.search.mode = Mode::Editing;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    pub(crate) fn search_body(
        &self,
        pins: impl IntoElement,
        rows: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.search.query.trim().is_empty() {
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(pins)
                .child(rows)
                .into_any_element();
        }
        let names = self.names();
        let hits = self.search.hits.iter().filter_map(|hit| {
            self.sidebar
                .rows
                .iter()
                .find(|r| r.thread == hit.thread)
                .map(|r| (r, hit))
        });
        let entries = names
            .iter()
            .map(|r| (*r, None))
            .chain(hits.map(|(r, h)| (r, Some(h))));
        div()
            .id("search-results")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.search.list)
            .children(entries.enumerate().map(|(i, (row, hit))| {
                let first = i == 0 || i == names.len();
                let label = if hit.is_some() { "Messages" } else { "Chats" };
                div()
                    .flex_none()
                    .when(first, |d| {
                        d.child(
                            div()
                                .px(px(18.))
                                .py(px(7.))
                                .text_size(px(13.))
                                .text_color(color(self.palette.mute))
                                .child(label),
                        )
                    })
                    .child(self.result(i, row, hit, cx))
            }))
            .children(self.feedback(names.is_empty() && self.search.hits.is_empty(), cx))
            .into_any_element()
    }

    fn clear_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = self.palette;
        div()
            .id("clear-search")
            .tab_stop(true)
            .cursor_pointer()
            .aria_label("Clear search")
            .text_color(color(p.mute))
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .child("×")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.dismiss_search(cx);
                cx.stop_propagation();
                cx.notify();
            }))
    }

    fn snippet(&self, row: &Row, hit: Option<&MessageHit>) -> Div {
        let p = self.palette;
        let preview = div()
            .text_size(px(14.))
            .text_color(color(p.mute))
            .line_clamp(3);
        if let Some(hit) = hit {
            let mut line = format!("{} · ", self.sender(&hit.who, row));
            let mut marks = Vec::new();
            for part in &hit.parts {
                let start = line.len();
                line.push_str(&part.text);
                if part.marked {
                    marks.push((
                        start..line.len(),
                        HighlightStyle {
                            color: Some(color(p.foreground)),
                            font_weight: Some(FontWeight::SEMIBOLD),
                            ..HighlightStyle::default()
                        },
                    ));
                }
            }
            preview.child(StyledText::new(line).with_highlights(marks))
        } else {
            preview.truncate().child(row.last.clone())
        }
    }

    fn result(
        &self,
        i: usize,
        row: &Row,
        hit: Option<&MessageHit>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = self.palette;
        let thread = row.thread.clone();
        let selected = hit.cloned();
        let frame = self
            .search
            .row_images
            .get(&row.bird)
            .and_then(|key| self.birds.image(key));
        let text = div()
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(self.result_heading(row, hit))
            .child(self.snippet(row, hit));
        div()
            .id(("hit", i))
            .mx(px(8.))
            .my(px(2.))
            .p(px(10.))
            .rounded(px(12.))
            .flex()
            .items_center()
            .flex_none()
            .min_w_0()
            .gap(px(7.))
            .cursor_pointer()
            .when(self.search.index == i, |d| d.bg(color(p.card)))
            .hover(|d| d.bg(color(p.line)))
            .child(bird(frame, 42., p.card))
            .child(text)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.search.index = i;
                if let Some(hit) = selected.clone() {
                    desk.goto_hit(hit, cx);
                } else {
                    desk.open(thread.clone(), cx);
                }
            }))
            .into_any_element()
    }

    pub(crate) fn sender(&self, who: &str, row: &Row) -> String {
        match who {
            "owner" => "You".to_owned(),
            "reply" => row.name.clone(),
            _ => self
                .home
                .as_ref()
                .and_then(|home| home.personas.iter().find(|p| p.persona.id == who))
                .map_or_else(|| who.to_owned(), |p| p.persona.name.clone()),
        }
    }

    fn feedback(&self, empty: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette;
        let text = match self.search.phase {
            Phase::Waiting | Phase::Fetching => "Searching messages…",
            Phase::Failed if self.offline => "Offline. Messages are unavailable.",
            Phase::Failed => "Couldn’t search messages",
            Phase::Shorter => "Try a shorter search.",
            Phase::Found if empty => "No matches",
            _ => return None,
        };
        let retry = (self.search.phase == Phase::Failed).then(|| {
            div()
                .id("retry-search")
                .p(px(10.))
                .cursor_pointer()
                .text_color(color(p.foreground))
                .child("Retry")
                .on_click(cx.listener(|d, _, _, cx| {
                    d.search.edit(d.search.query.clone());
                    cx.notify();
                }))
        });
        Some(
            div()
                .p(px(16.))
                .text_size(px(14.))
                .text_color(color(p.mute))
                .child(text)
                .children(retry)
                .into_any_element(),
        )
    }
}

fn lens(ink: u32) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .relative()
        .child(
            div()
                .size(px(13.))
                .rounded_full()
                .border_2()
                .border_color(color(ink)),
        )
        .children((0_u8..5).map(|i| {
            let point = px(10. + f32::from(i));
            div()
                .absolute()
                .top(point)
                .left(point)
                .size(px(2.4))
                .bg(color(ink))
                .rounded_full()
        }))
}
