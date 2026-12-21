//! Composer popovers and attachment strip: `+` menu (Attach file + commands), `/model` picker, slash command
//! filter list, and removable attachment chips.

use gpui::{
    Context, Div, FontWeight, InteractiveElement, ParentElement, PathPromptOptions,
    StatefulInteractiveElement, Styled, div, px,
};

use super::super::Desk;
use super::super::style::{color, faded};
use crate::model::composer::{AttachedFile, COMMANDS, Command};

impl Desk {
    pub(super) fn attached_strip_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let files = self.composer.files();
        if files.is_empty() {
            return None;
        }
        let p = self.palette;
        let chips = files.iter().enumerate().map(|(i, f)| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .py(px(4.))
                .rounded_full()
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.edge))
                .text_size(px(13.))
                .child(f.name.clone())
                .child(
                    div()
                        .id(gpui::SharedString::from(format!("att-rm-{i}")))
                        .text_color(color(p.mute))
                        .child("×")
                        .on_click(cx.listener(move |desk, _, _, cx| {
                            desk.composer.remove_file(i);
                            cx.notify();
                        })),
                )
        });
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .mb(px(8.))
                .children(chips),
        )
    }

    pub(super) fn composer_menu_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.composer_menu {
            return None;
        }
        let p = self.palette;
        let attach = div()
            .id("menu-attach")
            .flex()
            .justify_between()
            .px(px(14.))
            .py(px(8.))
            .font_weight(FontWeight::MEDIUM)
            .child("Attach file…")
            .child(div().text_color(color(p.mute)).child("Files"))
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.composer_menu = false;
                Self::pick_attachments(cx);
                cx.notify();
            }));
        let cmds = COMMANDS.into_iter().enumerate().map(|(n, c)| {
            div()
                .id(gpui::SharedString::from(format!("menu-cmd-{n}")))
                .flex()
                .justify_between()
                .px(px(14.))
                .py(px(6.))
                .child(format!("{} {}", c.name, c.hint))
                .child(div().text_color(color(p.mute)).child(c.whose))
                .on_click(cx.listener(move |desk, _, _, cx| {
                    desk.composer_menu = false;
                    desk.run_or_fill_command(c, cx);
                    cx.notify();
                }))
        });
        Some(
            div()
                .mb(px(8.))
                .py(px(6.))
                .rounded(px(14.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.edge))
                .child(attach)
                .children(cmds),
        )
    }

    pub(super) fn model_picker_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let offers = self.model_picker.as_ref()?;
        let p = self.palette;
        let default_row = div()
            .id("model-default")
            .flex()
            .justify_between()
            .px(px(14.))
            .py(px(6.))
            .child("default")
            .child(div().text_color(color(p.mute)).child("agent default"))
            .on_click(cx.listener(|desk, _, _, cx| desk.pick_model(String::new(), cx)));
        let mut rows = Vec::new();
        for offer in offers {
            for entry in &offer.models {
                let id = entry.id.clone();
                let idx = rows.len();
                rows.push(
                    div()
                        .id(gpui::SharedString::from(format!("model-opt-{idx}")))
                        .flex()
                        .justify_between()
                        .px(px(14.))
                        .py(px(6.))
                        .child(entry.name.clone())
                        .child(div().text_color(color(p.mute)).child(offer.agent.clone()))
                        .on_click(cx.listener(move |desk, _, _, cx| {
                            desk.pick_model(id.clone(), cx);
                        })),
                );
            }
        }
        Some(
            div()
                .mb(px(8.))
                .py(px(6.))
                .rounded(px(14.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.edge))
                .child(default_row)
                .children(rows),
        )
    }

    /// Opens the macOS file picker and attaches chosen files to the composer.
    fn pick_attachments(cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach files".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let mut loaded = Vec::new();
            let mut err = None;
            for path in paths {
                let name = path
                    .file_name()
                    .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
                match std::fs::read(&path) {
                    Ok(data) => loaded.push(AttachedFile { name, data }),
                    Err(e) => err = Some(format!("Couldn't read {name}: {e}")),
                }
            }
            this.update(cx, |desk, cx| {
                for f in loaded {
                    desk.composer.attach(f);
                }
                if let Some(msg) = err {
                    desk.error = Some(msg);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn run_or_fill_command(&mut self, c: Command, cx: &mut Context<Self>) {
        match c.name {
            "/new" => self.new_chat(),
            "/stop" => self.stop(cx),
            "/model" => {
                if self.chat.is_some() {
                    self.open_model_picker(cx);
                } else {
                    self.error = Some("Pick a chat before changing its model.".into());
                }
            }
            _ => self.composer.pick(&c),
        }
    }

    /// The slash commands matching what's typed, while `/` starts the field.
    pub(super) fn slash_list(&self, cx: &mut Context<Self>) -> Option<Div> {
        let p = self.palette;
        let commands = self.composer.commands();
        (!commands.is_empty()).then(|| {
            let rows = commands.into_iter().enumerate().map(|(n, c)| {
                let row = div()
                    .id(gpui::SharedString::from(format!("cmd-{n}")))
                    .flex()
                    .justify_between()
                    .px(px(14.))
                    .py(px(6.))
                    .child(format!("{} {}", c.name, c.hint))
                    .child(div().text_color(color(p.mute)).child(c.whose));
                let row = if n == 0 {
                    row.bg(faded(p.lead, 0.18))
                } else {
                    row
                };
                row.on_click(cx.listener(move |desk, _, _, cx| {
                    desk.composer.pick(&c);
                    cx.notify();
                }))
            });
            div()
                .mb(px(8.))
                .py(px(6.))
                .rounded(px(14.))
                .bg(color(p.card))
                .border_1()
                .border_color(color(p.edge))
                .children(rows)
        })
    }
}
