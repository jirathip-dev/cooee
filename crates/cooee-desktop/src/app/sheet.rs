use std::any::Any;

use cooee_birds::BirdLook;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, KeyDownEvent,
    Keystroke, ParentElement, SharedString, StatefulInteractiveElement, Styled, deferred, div, px,
};

use crate::app::Desk;
use crate::shared::icons::icon;
use crate::shared::style::{button, color, faded, round};
use crate::shared::typing::typed;

pub(crate) trait Sheet: Any {
    fn width(&self) -> f32;
    fn view(&self, desk: &Desk, cx: &mut Context<Desk>) -> Div;
    fn text(&mut self) -> Option<&mut String>;
    fn lines(&self) -> bool {
        false
    }
    fn asks(&self) -> bool {
        false
    }
    fn submits(&self, k: &Keystroke) -> bool {
        k.key == "enter" && !self.asks() && (!self.lines() || k.modifiers.platform)
    }
    fn edit(&mut self, k: &Keystroke, cx: &App) {
        let lines = self.lines();
        let Some(text) = self.text() else {
            return;
        };
        if k.key == "enter" {
            text.push('\n');
        } else if let Some(next) = typed(k, text.clone(), lines, cx) {
            *text = next;
        }
    }
    fn next(&mut self) {}
    fn back(&mut self) -> bool {
        false
    }
    fn over(&self, _: &Desk, _: &mut Context<Desk>) -> Option<AnyElement> {
        None
    }
    fn birds(&self) -> Vec<BirdLook> {
        Vec::new()
    }
    fn busy(&self) -> bool;
    fn submit(&self) -> fn(&mut Desk, &mut Context<Desk>);
}

impl Desk {
    pub(crate) fn open_sheet(&mut self, sheet: impl Sheet) {
        if self.sheet.as_ref().is_none_or(|open| !open.busy()) {
            self.sheet = Some(Box::new(sheet));
        }
    }

    pub(crate) fn has_sheet(&self) -> bool {
        self.sheet.is_some()
    }

    pub(crate) fn sheet<S: Sheet>(&mut self) -> Option<&mut S> {
        let sheet: &mut dyn Any = self.sheet.as_mut()?.as_mut();
        sheet.downcast_mut()
    }

    pub(crate) fn finish_sheet<S: Sheet>(&mut self) {
        if self.sheet::<S>().is_some() {
            self.sheet = None;
        }
    }

    pub(crate) fn dismiss_sheet(&mut self) {
        if self.sheet.as_mut().is_some_and(|s| !s.busy() && !s.back()) {
            self.sheet = None;
        }
    }

    pub(crate) fn sheet_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        let Some(sheet) = &mut self.sheet else {
            return false;
        };
        let k = &event.keystroke;
        match k.key.as_str() {
            "escape" => self.dismiss_sheet(),
            "tab" => sheet.next(),
            _ if sheet.submits(k) => {
                let submit = sheet.submit();
                submit(self, cx);
            }
            _ => sheet.edit(k, cx),
        }
        cx.notify();
        true
    }

    pub(super) fn sheet_birds(&self) -> Vec<BirdLook> {
        self.sheet.as_ref().map_or_default(|sheet| sheet.birds())
    }

    pub(super) fn sheet_view(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(sheet) = &self.sheet else {
            return Vec::new();
        };
        let card = div()
            .occlude()
            .w(px(sheet.width()))
            .max_h_full()
            .flex()
            .flex_col()
            .p(px(22.))
            .rounded(px(20.))
            .bg(color(self.palette.background))
            .shadow_2xl()
            .text_size(px(15.))
            .line_height(px(21.))
            .child(sheet.view(self, cx).min_h_0().flex().flex_col());
        let veil = div()
            .id("sheet")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .p(px(24.))
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(faded(0, 0.38))
            .child(card);
        let veil = deferred(veil).with_priority(1).into_any_element();
        [veil].into_iter().chain(sheet.over(self, cx)).collect()
    }

    pub(crate) fn sheet_title(
        &self,
        title: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Div {
        let close = round(icon("close", 18., self.palette.foreground), self.palette)
            .id("sheet-close")
            .aria_label("Close")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.dismiss_sheet();
                cx.notify();
            }));
        let title = div().child(title.into());
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .child(title.text_size(px(18.)).font_weight(FontWeight::BOLD))
            .child(close)
    }

    pub(crate) fn sheet_buttons(
        &self,
        label: impl Into<SharedString>,
        ready: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let cancel = button("Cancel", false, self.palette)
            .id("sheet-cancel")
            .on_click(cx.listener(|desk, _, _, cx| {
                desk.dismiss_sheet();
                cx.notify();
            }));
        let submit = button(label, true, self.palette)
            .id("sheet-submit")
            .when(!ready, |d| d.opacity(0.45))
            .on_click(cx.listener(|desk, _, _, cx| {
                if let Some(submit) = desk.sheet.as_ref().map(|s| s.submit()) {
                    submit(desk, cx);
                }
            }));
        div()
            .mt(px(18.))
            .flex()
            .flex_none()
            .justify_end()
            .gap(px(10.))
            .child(cancel)
            .child(submit)
    }
}
