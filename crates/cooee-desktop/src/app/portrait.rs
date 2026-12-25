use std::time::{Duration, Instant};

use cooee_birds::{BirdCue, BirdLook, BirdTouch};
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Pixels, Point, StatefulInteractiveElement, Styled, div, px,
};

use crate::app::Desk;
use crate::shared::lane::Lane;
use crate::shared::style::{bird, color};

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
    pub tools: Option<usize>,
    scrolling: Option<Instant>,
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

    pub(crate) fn reading(&mut self) {
        self.scrolling = Some(Instant::now());
    }

    fn opacity(&self) -> f32 {
        self.scrolling.map_or(1., |t| {
            ((t.elapsed().as_secs_f32() - 0.14) / 0.18).clamp(0., 1.)
        })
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
        let row = self.sidebar.rows.iter().find(|row| row.thread == id);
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
        if self.chat.as_ref().is_none_or(|chat| chat.thread != id) {
            self.voice.set_thread(None, false);
        }
        self.chat = None;
        self.error = None;
    }

    pub(crate) fn update_portrait(&mut self) {
        if let Some(chat) = &self.chat {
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

    fn interactive_bird(&self, name: &str, look: BirdLook, cx: &mut Context<Self>) -> AnyElement {
        figure(self, "header", look, 68.)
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

    pub(crate) fn chat_header(
        &self,
        name: &str,
        look: BirdLook,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let p = self.palette;
        let waiting = self
            .portrait
            .opening
            .as_ref()
            .is_some_and(|w| w.failed.is_none());
        let image = self.interactive_bird(name, look, cx);
        let pill = div()
            .id("bird-profile")
            .mt(px(3.))
            .max_w_full()
            .px(px(14.))
            .py(px(4.))
            .rounded_full()
            .bg(color(p.card))
            .border_1()
            .border_color(color(p.edge))
            .text_size(px(14.))
            .font_weight(FontWeight::MEDIUM)
            .opacity(if cx.reduce_motion() {
                1.
            } else {
                self.portrait.opacity()
            })
            .truncate()
            .cursor_pointer()
            .aria_label(format!("Profile for {name}"))
            .child(if waiting {
                format!("{name}   Loading…")
            } else {
                name.to_owned()
            })
            .on_click(cx.listener(|desk, _, _, cx| {
                if desk.chat.is_some() {
                    desk.portrait.profile = !desk.portrait.profile;
                    cx.notify();
                }
            }));
        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(11.))
            .pb(px(12.))
            .child(image)
            .child(pill)
    }

    pub(crate) fn opening_view(&self, state: &Opening, cx: &mut Context<Self>) -> AnyElement {
        let mut pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .items_center()
            .child(self.chat_header(&state.name, state.bird, cx));
        if let Some(problem) = &state.failed {
            let id = state.id.clone();
            pane = pane
                .child(
                    div()
                        .mt(px(54.))
                        .text_color(color(self.palette.mute))
                        .child("Couldn’t open this chat"),
                )
                .child(div().px(px(20.)).text_size(px(13.)).child(problem.clone()))
                .child(
                    div()
                        .id("retry-open")
                        .mt(px(16.))
                        .px(px(18.))
                        .py(px(8.))
                        .rounded_full()
                        .bg(color(self.palette.card))
                        .child("Retry")
                        .cursor_pointer()
                        .on_click(cx.listener(move |desk, _, _, cx| desk.open(id.clone(), cx))),
                );
        }
        pane.into_any_element()
    }

    pub(crate) fn activity(&self) -> Option<(BirdCue, String)> {
        let chat = self.chat.as_ref()?;
        if self.portrait.landed() {
            return Some((BirdCue::Land, "Done".into()));
        }
        if !chat.queues() {
            return None;
        }
        Some(chat.running_step().map_or_else(
            || (BirdCue::Rest, "Thinking…".into()),
            |step| (BirdCue::Peck, step),
        ))
    }

    pub(crate) fn status_line(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (cue, label) = self.activity()?;
        let chat = self.chat.as_ref()?;
        if cue == BirdCue::Land && cx.reduce_motion() {
            return None;
        }
        let p = self.palette;
        let stop = (cue != BirdCue::Land).then(|| {
            div()
                .id("stop")
                .size(px(28.))
                .flex_none()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(color(p.foreground))
                .child(div().size(px(10.)).rounded(px(2.)).bg(color(p.background)))
                .cursor_pointer()
                .aria_label("Stop response")
                .on_click(cx.listener(|desk, _, _, cx| {
                    desk.stop(cx);
                }))
        });
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(9.))
                .pt(px(8.))
                .child(figure(self, "activity", chat.bird, 28.))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .truncate()
                        .text_color(color(p.mute))
                        .text_size(px(14.))
                        .child(label),
                )
                .children(stop)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests;
