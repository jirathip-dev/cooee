#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Words {
    text: String,
    at: usize,
}

impl Words {
    pub(super) fn new(text: &str) -> Self {
        Self {
            at: text.len(),
            text: text.to_owned(),
        }
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn split(&self) -> (&str, &str) {
        self.text.split_at(self.at)
    }

    pub(super) fn before(&mut self, before: &str) {
        let after = self.split().1.to_owned();
        self.at = before.len();
        self.text = format!("{before}{after}");
    }

    pub(super) fn line(&self) -> (usize, usize) {
        let (before, _) = self.split();
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        (before.matches('\n').count(), self.at - start)
    }

    pub(super) fn go(&mut self, line: usize, at: usize) {
        let mut start = 0;
        for (n, words) in self.text.split('\n').enumerate() {
            if n == line {
                let most = at.min(words.len());
                let near = (0..=most).rev().find(|i| words.is_char_boundary(*i));
                self.at = start + near.unwrap_or_default();
                return;
            }
            start += words.len() + 1;
        }
        self.at = self.text.len();
    }

    pub(super) fn step(&mut self, key: &str, far: bool) -> bool {
        let (before, after) = self.split();
        let (line, column) = self.line();
        let letters = before.chars().rev().take_while(|c| *c != '\n').count();
        match key {
            "left" if !far => self.at -= before.chars().next_back().map_or(0, char::len_utf8),
            "right" if !far => self.at += after.chars().next().map_or(0, char::len_utf8),
            "left" | "home" => self.at -= column,
            "right" | "end" => self.at += after.find('\n').unwrap_or(after.len()),
            "up" if far || line == 0 => self.at = 0,
            "up" => self.level(line - 1, letters),
            "down" if far => self.at = self.text.len(),
            "down" => self.level(line + 1, letters),
            "backspace" if far => {
                let kept = before.split_at(self.at - column).0.to_owned();
                self.before(&kept);
            }
            _ => return false,
        }
        true
    }

    fn level(&mut self, line: usize, letters: usize) {
        let words = self.text.split('\n').nth(line);
        let at = words.map_or(0, |w| w.chars().take(letters).map(char::len_utf8).sum());
        self.go(line, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(w: &Words) -> String {
        let (before, after) = w.split();
        format!("{before}|{after}")
    }

    #[test]
    fn text_is_typed_and_deleted_where_the_caret_is() {
        let mut w = Words::new("1. Pack\n2. Go");
        assert_eq!(shown(&w), "1. Pack\n2. Go|");
        assert!(w.step("up", false));
        assert_eq!(shown(&w), "1. Pa|ck\n2. Go");
        w.before("1. Par");
        assert_eq!(shown(&w), "1. Par|ck\n2. Go");
        w.before("");
        assert_eq!(w.text(), "ck\n2. Go");
        assert!(w.step("end", false) && !w.step("backspace", false));
        assert!(w.step("down", true) && w.step("backspace", true));
        assert_eq!(shown(&w), "ck\n|");
    }

    #[test]
    fn the_caret_moves_by_letters_lines_and_to_the_ends() {
        let mut w = Words::new("héllo\nhi\n\nwörld");
        let mut after = |keys: &[(&str, bool)]| {
            for (key, far) in keys {
                assert!(w.step(key, *far), "{key}");
            }
            shown(&w)
        };
        assert_eq!(after(&[("up", true)]), "|héllo\nhi\n\nwörld");
        assert_eq!(after(&[("left", false)]), "|héllo\nhi\n\nwörld");
        assert_eq!(
            after(&[("right", false), ("right", false), ("right", false)]),
            "hél|lo\nhi\n\nwörld"
        );
        assert_eq!(after(&[("down", false)]), "héllo\nhi|\n\nwörld");
        assert_eq!(after(&[("down", false)]), "héllo\nhi\n|\nwörld");
        assert_eq!(after(&[("down", false)]), "héllo\nhi\n\n|wörld");
        assert_eq!(after(&[("right", true)]), "héllo\nhi\n\nwörld|");
        assert_eq!(after(&[("down", false)]), "héllo\nhi\n\nwörld|");
        assert_eq!(after(&[("home", false)]), "héllo\nhi\n\n|wörld");
        assert!(!w.step("a", false));
    }

    #[test]
    fn a_click_puts_the_caret_between_letters() {
        let mut w = Words::new("héllo\nhi");
        w.go(0, 2);
        assert_eq!((shown(&w).as_str(), w.line()), ("h|éllo\nhi", (0, 1)));
        w.go(1, 99);
        assert_eq!((shown(&w).as_str(), w.line()), ("héllo\nhi|", (1, 2)));
        w.go(7, 0);
        assert_eq!(shown(&w), "héllo\nhi|");
    }
}
