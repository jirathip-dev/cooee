use std::time::{Duration, Instant};

use cooee_birds::{BirdCue, BirdLook, BirdTouch};
use cooee_proto::BirdMood;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels,
    Point, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::shared::lane::Lane;
use crate::shared::style::bird;

pub(crate) struct Activity {
    pub cue: BirdCue,
    pub mood: BirdMood,
    pub bird: BirdLook,
    pub words: String,
}

pub(crate) struct Opening {
    pub id: String,
    pub name: String,
    pub bird: BirdLook,
    pub failed: Option<String>,
}

#[derive(Default)]
pub(crate) struct Portrait {
    pub opening: Option<Opening>,
    pub profile: bool,
    pub tools: Option<u64>,
    pressed: Option<(Instant, Point<Pixels>)>,
    petting: bool,
    turn: Turn,
}

#[derive(Default)]
enum Turn {
    #[default]
    Rest,
    Working(Option<u64>),
    Stopped,
    Landed(Instant),
}

impl Portrait {
    pub(crate) fn stop(&mut self) {
        self.turn = Turn::Stopped;
    }

    pub(crate) fn observe(&mut self, lane: Lane, latest: Option<u64>) {
        match (&self.turn, lane) {
            (Turn::Working(_) | Turn::Stopped, Lane::Working) | (Turn::Landed(_), Lane::Done) => {}
            (_, Lane::Working) => self.turn = Turn::Working(latest),
            (Turn::Working(before), Lane::Done) if latest > *before => {
                self.turn = Turn::Landed(Instant::now());
            }
            _ => self.turn = Turn::Rest,
        }
    }

    pub(crate) fn landed(&self) -> bool {
        matches!(self.turn, Turn::Landed(t) if t.elapsed() < Duration::from_millis(1200))
    }
}

pub(crate) fn figure(desk: &Desk, key: &str, look: BirdLook, h: f32) -> gpui::Div {
    let metrics = look.portrait(desk.palette.dark);
    let side = h * metrics.scale;
    let width = h * 1.06;
    div().relative().flex_none().w(px(width)).h(px(h)).child(
        div()
            .absolute()
            .top(px(h * metrics.top))
            .left(px((width - side) * 0.5))
            .child(bird(desk.birds.image(key), side, desk.palette.card)),
    )
}

impl Desk {
    pub(crate) fn begin_portrait(&mut self, id: &str) {
        self.birds.reset_header();
        let row = self.home.row(id);
        let opening = Opening {
            id: id.to_owned(),
            name: row.map_or_else(|| "Chat".to_owned(), |row| row.name.clone()),
            bird: row.map_or_else(|| BirdLook::of(None, id), |row| row.bird),
            failed: None,
        };
        self.portrait = Portrait {
            opening: Some(opening),
            ..Portrait::default()
        };
        self.groups.leave();
        self.chat.open = None;
        self.error = None;
    }

    pub(crate) fn close_panel(&mut self) {
        self.portrait.profile = false;
        self.chat.fields.leave_title();
    }

    pub(crate) fn update_portrait(&mut self) {
        if let Some(chat) = &self.chat.open {
            self.portrait.observe(chat.lane(), chat.last_reply());
        }
    }

    pub(crate) fn press_tick(&mut self) {
        if let Some((since, _)) = self.portrait.pressed
            && !self.portrait.petting
            && since.elapsed() >= Duration::from_millis(380)
        {
            self.pet();
        }
    }

    fn pet(&mut self) {
        self.portrait.petting = true;
        self.birds
            .touch
            .record(BirdTouch::PetBegan, self.started.elapsed().as_secs_f32());
    }

    fn release_bird(&mut self, inside: bool) {
        if self.portrait.pressed.take().is_none() {
            return;
        }
        let touch = if std::mem::take(&mut self.portrait.petting) {
            BirdTouch::PetEnded
        } else if inside {
            BirdTouch::Poke
        } else {
            return;
        };
        self.birds
            .touch
            .record(touch, self.started.elapsed().as_secs_f32());
    }

    pub(crate) fn interactive_bird(
        &self,
        name: &str,
        look: BirdLook,
        side: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        figure(self, "header", look, side)
            .id("pet-bird")
            .cursor_pointer()
            .aria_label(format!("Poke {name} or hold to pet"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|desk, e: &gpui::MouseDownEvent, _, _| {
                    desk.portrait.pressed = Some((Instant::now(), e.position));
                }),
            )
            .on_mouse_move(cx.listener(|desk, e: &gpui::MouseMoveEvent, _, _| {
                if let Some((_, origin)) = desk.portrait.pressed
                    && !desk.portrait.petting
                    && ((origin.x - e.position.x).abs() + (origin.y - e.position.y).abs() > px(9.))
                {
                    desk.pet();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|desk, _, _, _| desk.release_bird(true)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|desk, _, _, _| desk.release_bird(false)),
            )
            .into_any_element()
    }

    pub(crate) fn activity(&self) -> Option<Activity> {
        let chat = self.chat.open.as_ref()?;
        if self.home.group(&chat.thread).is_some() {
            return self.group_activity(chat);
        }
        let of = |cue, mood, words| Activity {
            cue,
            mood,
            bird: chat.bird,
            words,
        };
        if self.portrait.landed() {
            return Some(of(BirdCue::Land, BirdMood::Idle, "Done".into()));
        }
        chat.queues().then(|| match chat.running_step() {
            None => of(BirdCue::Rest, BirdMood::Thinking, "Thinking…".into()),
            Some(step) => of(BirdCue::Peck, BirdMood::Thinking, step),
        })
    }
}

#[cfg(test)]
mod tests;
