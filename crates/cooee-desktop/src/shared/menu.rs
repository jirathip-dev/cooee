use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Window, anchored, deferred, div, px,
};

use crate::shared::style::{color, floating};
use crate::shared::theme::Palette;

pub(crate) fn line(label: impl Into<SharedString>, p: Palette) -> Stateful<gpui::Div> {
    let label = label.into();
    div()
        .id(ElementId::from(label.clone()))
        .flex()
        .items_center()
        .justify_between()
        .px(px(11.))
        .py(px(8.))
        .rounded(px(9.))
        .cursor_pointer()
        .hover(|d| d.bg(color(p.card)))
        .child(label)
}

pub(crate) fn popup(
    at: Point<Pixels>,
    lines: impl IntoIterator<Item = AnyElement>,
    p: Palette,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let list = floating(p)
        .id("menu-list")
        .occlude()
        .w(px(200.))
        .max_h(px(440.))
        .overflow_y_scroll()
        .p(px(5.))
        .rounded(px(14.))
        .text_size(px(14.))
        .children(lines);
    let behind = div()
        .id("menu-behind")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .on_mouse_down(MouseButton::Left, close)
        .child(
            anchored()
                .position(at)
                .snap_to_window_with_margin(px(12.))
                .child(list),
        );
    deferred(behind).with_priority(1).into_any_element()
}
