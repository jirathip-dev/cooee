use cooee_birds::{BirdCue, BirdLook};
use cooee_ffi::models::Seated;
use cooee_proto::{BirdMood, RoomTurn};
use gpui::{AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::app::Desk;
use crate::app::jobs::{row_key, still_key};
use crate::app::portrait::{Activity, figure};
use crate::features::chat::state::Chat;
use crate::features::home::state::Row;
use crate::shared::lane::Lane;

pub(crate) fn look(seat: &Seated) -> BirdLook {
    BirdLook::new(seat.bird.species, seat.bird.colorway)
}

fn words(taking: &RoomTurn, name: &str, waits: bool) -> String {
    if waits {
        return "Waiting for you".to_owned();
    }
    if taking.doing.is_empty() {
        return format!("{name} is replying…");
    }
    format!("{name} · {}", taking.doing)
}

impl Desk {
    pub(crate) fn group_activity(&self, chat: &Chat) -> Option<Activity> {
        let taking = chat.taking.as_ref()?;
        let bot = self.home.bots.iter().find(|b| b.id == taking.member)?;
        let waits = chat.lane() == Lane::Needs;
        Some(Activity {
            cue: if taking.doing.is_empty() {
                BirdCue::Rest
            } else {
                BirdCue::Peck
            },
            mood: if waits {
                BirdMood::NeedsYou
            } else {
                BirdMood::Thinking
            },
            bird: look(bot),
            words: words(taking, &bot.name, waits),
        })
    }

    pub(super) fn seat_bird(&self, seat: &Seated, height: f32) -> Div {
        let look = look(seat);
        figure(self, &still_key(look), look, height)
    }

    pub(super) fn stacked<'a>(
        &self,
        seats: impl IntoIterator<Item = &'a Seated>,
        side: f32,
    ) -> Div {
        let shown: Vec<_> = seats.into_iter().take(3).collect();
        let (part, spots): (f32, &[(f32, f32)]) = match shown.len() {
            0 | 1 => (0.8, &[(0.5, 0.5)]),
            2 => (0.74, &[(0.37, 0.42), (0.63, 0.58)]),
            _ => (0.62, &[(0.5, 0.36), (0.31, 0.63), (0.69, 0.63)]),
        };
        let height = side * part * 0.64;
        let width = height * 1.06;
        let birds = shown.into_iter().zip(spots).map(|(seat, (x, y))| {
            div()
                .absolute()
                .left(px(side * x - width / 2.))
                .top(px(side * y - height / 2.))
                .child(self.seat_bird(seat, height))
        });
        let birds: Vec<_> = birds.collect();
        div()
            .relative()
            .flex_none()
            .size(px(side))
            .children(birds.into_iter().rev())
    }

    pub(crate) fn row_bird(&self, row: &Row) -> Div {
        if row.members.is_empty() {
            return figure(self, &row_key(row), row.bird, 28.);
        }
        self.stacked(&row.members, 44.).mx(px(-7.))
    }

    pub(crate) fn pill_bird(&self, row: &Row) -> Div {
        if row.members.is_empty() {
            return figure(self, &row_key(row), row.bird, 24.);
        }
        self.stacked(&row.members, 36.).ml(px(-2.)).mr(px(-2.))
    }

    pub(crate) fn speaker(&self, id: &str) -> AnyElement {
        let bot = self.home.bots.iter().find(|b| b.id == id);
        let name = bot.map_or(id, |b| b.name.as_str());
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .ml(px(5.))
            .mb(px(-9.))
            .text_size(px(13.))
            .font_weight(FontWeight::SEMIBOLD)
            .children(bot.map(|b| self.seat_bird(b, 15.)))
            .child(name.to_owned())
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use cooee_proto::Reason;

    use super::*;

    #[test]
    fn the_line_says_who_has_the_turn_and_what_it_does() {
        let mut taking = RoomTurn::new("writer".to_owned(), Reason::Round);
        assert_eq!(words(&taking, "Writer", false), "Writer is replying…");
        "Making a page".clone_into(&mut taking.doing);
        assert_eq!(words(&taking, "Writer", false), "Writer · Making a page");
        assert_eq!(words(&taking, "Writer", true), "Waiting for you");
    }
}
