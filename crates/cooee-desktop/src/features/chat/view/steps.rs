use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::features::chat::state::{Row, ToolStatus};
use crate::shared::icons::icon;
use crate::shared::style::color;

fn numbers(group: &[Row]) -> impl Iterator<Item = u64> {
    group.iter().filter_map(|r| match r {
        Row::Tool { item, .. } => Some(*item),
        _ => None,
    })
}

const fn failed(row: &Row) -> bool {
    matches!(row, Row::Tool { status, .. } if matches!(status, ToolStatus::Failed))
}

impl Desk {
    pub(super) fn steps(&self, i: usize, group: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let first = numbers(group).next();
        let open = numbers(group).any(|id| self.portrait.tools == Some(id));
        let failed = group.iter().any(failed);
        let title = format!(
            "{} step{}{}",
            group.len(),
            if group.len() == 1 { "" } else { "s" },
            if failed { " · Failed" } else { "" }
        );
        let trigger = div()
            .id(("steps", i))
            .tab_stop(true)
            .cursor_pointer()
            .flex()
            .items_center()
            .gap(px(6.))
            .pl(px(4.))
            .self_start()
            .text_size(px(13.5))
            .text_color(color(if failed {
                self.palette.red
            } else {
                self.palette.mute
            }))
            .aria_label(format!(
                "{} {title}",
                if open { "Collapse" } else { "Expand" }
            ))
            .child(icon(
                if open { "open" } else { "right" },
                14.,
                self.palette.mute,
            ))
            .child(title)
            .on_click(cx.listener(move |desk, _, _, cx| {
                desk.portrait.tools = first.filter(|_| !open);
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .min_w_0()
            .child(trigger)
            .children(group.iter().filter(|_| open).filter_map(|row| match row {
                Row::Tool {
                    verb,
                    subject,
                    status,
                    ..
                } => Some(self.tool(verb, subject, *status)),
                _ => None,
            }))
            .into_any_element()
    }

    fn tool(&self, verb: &str, subject: &str, status: ToolStatus) -> AnyElement {
        let p = self.palette;
        let (mark, tone) = match status {
            ToolStatus::Done | ToolStatus::Running => ("check", p.mute),
            ToolStatus::Failed => ("close", p.red),
        };
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(9.))
            .py(px(5.))
            .text_size(px(14.))
            .child(icon(mark, 16., tone))
            .child(div().font_weight(FontWeight::MEDIUM).child(verb.to_owned()))
            .child(
                div()
                    .min_w_0()
                    .text_color(color(p.mute))
                    .truncate()
                    .child(subject.to_owned()),
            )
            .into_any_element()
    }

    pub(super) fn queued(&self, text: &str, random_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let p = self.palette;
        let (now_id, gone_id) = (random_id.to_owned(), random_id.to_owned());
        let edit_text = text.to_owned();
        let edit_id = random_id.to_owned();
        let actions = div()
            .flex()
            .gap(px(12.))
            .child(
                div()
                    .id(gpui::SharedString::from(format!("now-{random_id}")))
                    .font_weight(FontWeight::MEDIUM)
                    .child("send now")
                    .on_click(
                        cx.listener(move |desk, _, _, cx| desk.requeue(now_id.clone(), true, cx)),
                    ),
            )
            .child(
                div()
                    .id(gpui::SharedString::from(format!("edit-{random_id}")))
                    .text_color(color(p.mute))
                    .child("edit")
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        desk.chat.composer.draft.insert(&edit_text);
                        desk.requeue(edit_id.clone(), false, cx);
                    })),
            )
            .child(
                div()
                    .id(gpui::SharedString::from(format!("rm-{random_id}")))
                    .text_color(color(p.red))
                    .child("remove")
                    .on_click(
                        cx.listener(move |desk, _, _, cx| desk.requeue(gone_id.clone(), false, cx)),
                    ),
            );
        div()
            .flex()
            .justify_between()
            .text_size(px(14.))
            .text_color(color(p.mute))
            .min_w_0()
            .gap(px(8.))
            .child(div().min_w_0().flex_1().truncate().child(text.to_owned()))
            .child(actions.flex_none())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_group_of_steps_is_found_by_any_of_its_steps() {
        let step = |item| Row::Tool {
            item,
            verb: "run".into(),
            subject: String::new(),
            status: ToolStatus::Failed,
        };
        let opened = numbers(&[step(4), step(5)]).next();
        let longer = [step(2), step(3), step(4), step(5), step(6)];
        assert!(numbers(&longer).any(|id| Some(id) == opened));
        assert!(!numbers(&[step(7)]).any(|id| Some(id) == opened));
        assert!(failed(&step(1)) && !failed(&Row::Note(String::new())));
    }
}
