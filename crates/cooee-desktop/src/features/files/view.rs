use cooee_viewer::Viewer;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::app::Desk;
use crate::features::files::pane::OpenFile;
use crate::shared::icons::icon;
use crate::shared::style::{button, color, round};

const WIDTH: f32 = 470.;
const ROUND: f32 = 12.;
const FRAME: f32 = 10.;

impl Desk {
    pub(crate) fn files_view(
        &mut self,
        wide: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.files.open.as_mut()?;
        if let (None, Some(ready)) = (&open.viewer, &mut open.ready)
            && let Some(content) = ready.content.take()
        {
            match Viewer::new(content, window, cx) {
                Ok(viewer) => open.viewer = Some(viewer),
                Err(e) => open.problem = Some(e),
            }
        }
        let open = self.files.open.as_ref()?;
        let p = self.palette;
        let panel = div()
            .id("files")
            .flex()
            .flex_col()
            .flex_none()
            .when(!wide, |d| d.absolute().top_0().right_0().occlude())
            .w(px(WIDTH))
            .max_w_full()
            .h_full()
            .bg(color(p.background))
            .border_l_1()
            .border_color(color(p.line))
            .child(self.files_head(open, cx))
            .child(self.files_body(open, cx));
        Some(panel.into_any_element())
    }

    fn files_head(&self, open: &OpenFile, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let words = div()
            .min_w_0()
            .flex_1()
            .child(
                div()
                    .truncate()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(open.file.title.clone()),
            )
            .child(
                div()
                    .truncate()
                    .text_size(px(13.))
                    .text_color(color(p.mute))
                    .child(open.from.clone()),
            );
        let share = open.viewer.is_some() && open.ready.is_some();
        let share = share.then(|| {
            round(icon("share", 19., p.foreground), p)
                .id("share-file")
                .aria_label("Share")
                .on_click(cx.listener(|desk, _, _, _| {
                    let open = desk.files.open.as_ref();
                    if let Some((viewer, ready)) =
                        open.and_then(|o| o.viewer.as_ref().zip(o.ready.as_ref()))
                    {
                        viewer.share(&ready.saved);
                    }
                }))
        });
        let close = round(icon("close", 18., p.foreground), p)
            .id("close-file")
            .aria_label("Close")
            .on_click(cx.listener(|desk, _, window, cx| {
                desk.files.open = None;
                window.focus(&desk.focus, cx);
                cx.notify();
            }));
        div()
            .h(px(73.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .pl(px(16.))
            .pr(px(17.))
            .child(words)
            .children(share)
            .child(close)
    }

    fn files_body(&self, open: &OpenFile, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .mx(px(16.))
            .mb(px(17.))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .overflow_hidden()
            .text_size(px(14.))
            .text_color(color(p.mute));
        if let Some(viewer) = &open.viewer {
            let corners = div()
                .absolute()
                .inset(px(-FRAME))
                .rounded(px(ROUND + FRAME))
                .border(px(FRAME))
                .border_color(color(p.background));
            let edge = div()
                .absolute()
                .inset_0()
                .rounded(px(ROUND))
                .border_1()
                .border_color(color(p.edge));
            return body.child(viewer.view()).child(corners).child(edge);
        }
        if let Some(problem) = &open.problem {
            return body.px(px(24.)).child(problem.clone());
        }
        let Some(ready) = &open.ready else {
            return body.child("Opening…");
        };
        let saved = ready.saved.clone();
        body.child("Cooee can’t show this kind of file.").child(
            button("Show in Finder", false, p)
                .id("find-file")
                .on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&saved))),
        )
    }
}
