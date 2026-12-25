use cooee_ffi::models::{Seated, mention_parts};
use gpui::{
    Context, Div, FontWeight, HighlightStyle, InteractiveElement, KeyDownEvent, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, StyledText, div, px,
};

use crate::app::Desk;
use crate::shared::style::{color, floating};

#[derive(Default)]
pub(crate) struct Naming {
    index: usize,
    shut: bool,
}

fn typed(draft: &str) -> Option<&str> {
    let (before, name) = draft.rsplit_once('@')?;
    let mid_word = before
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);
    (!mid_word && !name.contains(char::is_whitespace)).then_some(name)
}

fn matches<'a>(draft: &str, seats: &'a [Seated]) -> Vec<&'a Seated> {
    let Some(typed) = typed(draft).map(str::to_lowercase) else {
        return Vec::new();
    };
    if seats.iter().any(|s| s.handle.to_lowercase() == typed) {
        return Vec::new();
    }
    let starts = |name: &str| name.to_lowercase().starts_with(&typed);
    let found = seats
        .iter()
        .filter(|s| starts(&s.handle) || starts(&s.name));
    found.collect()
}

pub(crate) fn bold(text: &str, bots: &[Seated]) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    let mut from = 0;
    let parts = mention_parts(text, bots).into_iter().filter_map(|part| {
        let at = from..from + part.text.len();
        from = at.end;
        part.marked.then_some((at, FontWeight::BOLD.into()))
    });
    parts.collect()
}

impl Desk {
    pub(crate) fn named_bots(&self) -> &[Seated] {
        let shown = self.visited().or_else(|| self.open_group());
        let group = shown.filter(|r| !r.members.is_empty());
        group.map_or(&[], |_| self.home.bots.as_slice())
    }

    pub(crate) fn named(&self, text: &str) -> StyledText {
        StyledText::new(text.to_owned()).with_highlights(bold(text, self.named_bots()))
    }

    fn naming(&self) -> Vec<&Seated> {
        let group = self.open_group().filter(|_| !self.groups.naming.shut);
        group.map_or_else(Vec::new, |row| {
            matches(self.chat.composer.draft.text(), &row.members)
        })
    }

    pub(crate) fn naming_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let count = self.naming().len();
        if count == 0 {
            return false;
        }
        let at = self.groups.naming.index;
        match event.keystroke.key.as_str() {
            "up" => self.groups.naming.index = (at + count - 1) % count,
            "down" => self.groups.naming.index = (at + 1) % count,
            "escape" => self.groups.naming.shut = true,
            "enter" | "tab" if !event.keystroke.modifiers.shift => self.pick_name(at),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn pick_name(&mut self, index: usize) {
        let handle = self.naming().get(index).map(|bot| bot.handle.clone());
        let draft = &mut self.chat.composer.draft;
        let length = typed(draft.text()).map(str::len);
        if let (Some(handle), Some(length)) = (handle, length) {
            draft.name(length, &handle);
        }
        self.groups.naming = Naming::default();
    }

    pub(crate) fn mention_list(&self, cx: &mut Context<Self>) -> Option<Div> {
        let bots = self.naming();
        if bots.is_empty() {
            return None;
        }
        let p = self.palette;
        let rows = bots.into_iter().enumerate();
        let rows: Vec<_> = rows.map(|(i, bot)| self.name_line(i, bot, cx)).collect();
        let list = floating(p)
            .absolute()
            .left_0()
            .bottom(px(10.))
            .occlude()
            .w(px(330.))
            .max_w_full()
            .p(px(5.))
            .rounded(px(14.))
            .text_size(px(14.))
            .children(rows)
            .child(
                div()
                    .mt(px(4.))
                    .border_t_1()
                    .border_color(color(p.line))
                    .px(px(11.))
                    .pt(px(7.))
                    .pb(px(6.))
                    .text_size(px(12.))
                    .line_height(px(17.))
                    .text_color(color(p.mute))
                    .child("Name a bot and only it answers. Name nobody and they answer in turn."),
            );
        Some(div().relative().child(list))
    }

    fn name_line(&self, i: usize, bot: &Seated, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = self.palette;
        let row = div()
            .id(("name", i))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(11.))
            .h(px(46.))
            .rounded(px(9.))
            .cursor_pointer()
            .hover(|d| d.bg(color(p.card)))
            .aria_label(format!("Name {}", bot.name))
            .child(self.seat_bird(bot, 19.))
            .child(
                div()
                    .flex_none()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(bot.name.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(color(p.mute))
                    .child(bot.job.clone()),
            );
        let row = if i == self.groups.naming.index {
            row.bg(color(p.card))
        } else {
            row
        };
        row.on_click(cx.listener(move |desk, _, _, cx| {
            desk.pick_name(i);
            cx.notify();
        }))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use cooee_proto::api::Home;
    use serde_json::json;

    use super::*;

    pub(in crate::features::groups) fn seat(id: &str, name: &str) -> Seated {
        let bot = json!({ "id": id, "name": name, "character": "", "instructions": "", "folder": "",
            "agent": "claude", "model": "", "effort": "", "unread": 0 });
        let home: Home =
            serde_json::from_value(json!({ "threads": [], "personas": [bot] })).unwrap();
        Seated::of(&home, id)
    }

    #[test]
    fn an_at_offers_the_bots_it_may_name_until_one_is_named_in_full() {
        let seats = [
            seat("chief", "Chief"),
            seat("cook", "Head Cook"),
            seat("writer", "Writer"),
        ];
        let ids = |draft: &str| -> Vec<String> {
            let found = matches(draft, &seats);
            found.into_iter().map(|s| s.id.clone()).collect()
        };
        assert_eq!(ids("Make it shorter @"), ["chief", "cook", "writer"]);
        assert_eq!(ids("@head"), ["cook"]);
        assert_eq!(ids("@W"), ["writer"]);
        for none in ["", "hi", "me@", "@chief", "@chief hi", "@nobody"] {
            assert!(ids(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn only_the_name_of_a_bot_is_bold() {
        let bots = [seat("chief", "Chief")];
        let found = bold("Ask @Chief or @sam", &bots);
        let at: Vec<_> = found
            .into_iter()
            .map(|(at, _)| (at.start, at.end))
            .collect();
        assert_eq!(at, [(4, 10)]);
        assert_eq!(bold("Ask @Chief", &[]).len(), 0);
    }
}
