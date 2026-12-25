use std::cell::Cell;
use std::rc::Rc;

use gpui::{Div, ParentElement, ScrollHandle, Styled, canvas, point, px};

use crate::shared::markdown::Block;
use crate::shared::style::color;

#[derive(Default)]
pub(crate) struct Found {
    pub(crate) item: u64,
    pub(crate) words: Vec<String>,
    pub(crate) scroll: ScrollHandle,
    placed: Rc<Cell<bool>>,
}

fn says(part: &[Block], words: &[String]) -> bool {
    let text: String = part.iter().map(|b| b.words() + " ").collect();
    let text = text.to_lowercase();
    words.iter().any(|w| text.contains(&w.to_lowercase()))
}

impl Found {
    pub(crate) fn new(item: u64, words: Vec<String>) -> Self {
        Self {
            item,
            words,
            ..Self::default()
        }
    }

    pub(super) fn part<'a>(&self, mut parts: impl Iterator<Item = &'a [Block]>) -> usize {
        parts.position(|p| says(p, &self.words)).unwrap_or(0)
    }

    pub(super) fn ring(&self, bubble: Div, lead: u32) -> Div {
        let (scroll, placed) = (self.scroll.clone(), self.placed.clone());
        let centre = canvas(
            move |bounds, window, cx| {
                if placed.replace(true) {
                    return;
                }
                window.defer(cx, move |window, _| {
                    let by = scroll.bounds().center().y - bounds.center().y;
                    scroll.set_offset(scroll.offset() + point(px(0.), by));
                    window.refresh();
                });
            },
            |_, (), _, _| {},
        );
        bubble
            .relative()
            .border_2()
            .border_color(color(lead))
            .px(px(12.))
            .py(px(8.))
            .child(centre.absolute().inset_0())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::markdown::{bubbles, parse};

    #[test]
    fn the_ring_goes_on_the_bubble_with_the_words() {
        let reply = parse("Two boats go.\n\n```\nnone\n```\n\nThe **Ferry** leaves at 9:20.");
        let part = |word: &str| Found::new(1, vec![word.into()]).part(bubbles(&reply));
        assert_eq!(part("ferry"), 2);
        assert_eq!(part("boats"), 0);
        assert_eq!(part("nowhere"), 0);
    }
}
