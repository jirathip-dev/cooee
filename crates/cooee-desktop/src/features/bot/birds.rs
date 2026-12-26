use cooee_birds::BirdLook;
use cooee_ffi::models::{BirdChoice, bird_choices};
use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

use super::sheet::{BotEdit, change};
use crate::app::Desk;
use crate::app::jobs::still_key;
use crate::shared::card::quiet;
use crate::shared::style::{bird, color};

impl BotEdit {
    pub(super) fn bird_picker(&self, desk: &Desk, cx: &Context<Desk>) -> Div {
        let draft = &self.on.draft;
        let shown = bird_choices(&draft.id, draft.avatar.clone());
        let row = || {
            div()
                .flex()
                .flex_none()
                .justify_center()
                .gap(px(8.))
                .mt(px(14.))
        };
        let birds = shown.birds.iter().filter(|_| shown.birds.len() > 1);
        let birds = birds.map(|b| pick(b, 62., &b.name, desk, cx).p(px(6.)));
        let colors = shown.colors.iter().map(|c| {
            let name = div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(color(if c.picked {
                    desk.palette.foreground
                } else {
                    desk.palette.mute
                }))
                .child(c.color.clone());
            pick(c, 44., &c.color, desk, cx)
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .pb(px(7.))
                .child(name)
        });
        let p = desk.palette;
        let keeps = shown.keeps.clone();
        div()
            .flex_none()
            .mb(px(14.))
            .child(row().children(birds))
            .when(!shown.colors.is_empty(), |d| {
                d.child(row().mt(px(8.)).children(colors))
            })
            .children(keeps.map(|said| quiet(said, p).mt(px(8.)).text_center()))
    }
}

fn pick(b: &BirdChoice, side: f32, word: &str, desk: &Desk, cx: &Context<Desk>) -> Stateful<Div> {
    let p = desk.palette;
    let look = BirdLook::new(b.bird.species, b.bird.colorway);
    let avatar = b.avatar.clone();
    let id = format!("bird-{side}-{word}");
    div()
        .id(SharedString::from(id))
        .aria_label(format!("{}, {}", b.name, b.color))
        .aria_selected(b.picked)
        .cursor_pointer()
        .rounded(px(18.))
        .when(b.picked, |d| d.bg(color(p.card)))
        .child(bird(desk.birds.image(&still_key(look)), side, p.card))
        .on_click(change(cx, move |s| {
            s.on.draft.avatar = Some(avatar.clone());
        }))
}
