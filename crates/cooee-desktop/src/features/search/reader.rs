use std::collections::HashMap;

use super::{Desk, HistoryLine, Visit};
use crate::app::jobs::row_key;
use crate::features::chat::state::{Mark, Row};
use crate::shared::icons::icon;
use crate::shared::markdown::parse;
use crate::shared::style::{button, color, round};
use cooee_proto::Clock;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};

pub(super) fn rows(lines: &[HistoryLine], clock: Clock, names: &HashMap<&str, String>) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut before = None;
    let mut speaker = "reply";
    for line in lines {
        if before.is_none_or(|at| clock.breaks(at, line.at)) {
            rows.push(Row::Day(clock.divider(line.at)));
        }
        before = Some(line.at);
        let mark = Mark {
            item: line.id,
            emojis: Vec::new(),
        };
        if line.who == "owner" {
            rows.push(Row::You {
                text: line.text.clone(),
                files: Vec::new(),
                mark,
            });
            continue;
        }
        if line.who != speaker {
            let name = names.get(line.who.as_str()).cloned();
            rows.extend(name.map(|name| Row::Speaker { name }));
            speaker = &line.who;
        }
        rows.push(Row::Agent {
            blocks: parse(&line.text),
            streaming: false,
            mark: Some(mark),
        });
    }
    rows
}

impl Desk {
    pub(crate) fn leave_hit(&mut self, cx: &mut Context<Self>) {
        self.search.visit = None;
        self.search.revision = self.search.revision.wrapping_add(1);
        self.resume_live(cx);
        cx.notify();
    }

    pub(crate) fn history_reader(&self, v: &Visit, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.visited() else {
            return div().into_any_element();
        };
        let id = row.thread.clone();
        let latest = round(icon("down", 19., self.palette.foreground), self.palette)
            .id("visit-latest")
            .aria_label("Jump to latest")
            .tab_stop(true)
            .absolute()
            .bottom(px(18.))
            .on_click(cx.listener(move |d, _, _, cx| d.open(id.clone(), cx)));
        let latest = div().flex().flex_none().justify_center().child(latest);
        let pill = self.chat_pill(&row.name, &row_key(row), row.bird);
        div()
            .relative()
            .min_w_0()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .text_size(px(15.))
            .line_height(px(21.))
            .child(self.past(&row.name, v, cx))
            .child(latest)
            .child(self.head(pill, Some(&row.thread), cx))
            .into_any_element()
    }

    fn past(&self, name: &str, v: &Visit, cx: &mut Context<Self>) -> AnyElement {
        if !v.failed && !v.lines.is_empty() {
            let speakers = v
                .lines
                .iter()
                .map(|l| l.who.as_str())
                .filter(|who| *who != "reply");
            let names = speakers.map(|who| (who, self.persona_name(who))).collect();
            let rows = rows(&v.lines, self.clock(), &names);
            let past = self.said(name, &rows, &v.found.scroll, None, cx);
            return past.pb(px(58.)).into_any_element();
        }
        let pane = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.));
        if !v.failed {
            let pane = pane.text_color(color(self.palette.mute));
            return pane.child("Loading messages…").into_any_element();
        }
        let hit = v.hit.clone();
        let retry = button("Retry", true, self.palette)
            .id("retry-context")
            .on_click(cx.listener(move |desk, _, _, cx| desk.goto_hit(hit.clone(), cx)));
        pane.child("Couldn’t open this message")
            .child(retry)
            .into_any_element()
    }
}
