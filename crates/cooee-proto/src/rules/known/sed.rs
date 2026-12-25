use super::{line::Word, options::Folders};

pub(super) fn runs(here: &Folders<'_>, args: &[Word]) -> bool {
    sed(here, args).is_some()
}

fn sed(here: &Folders<'_>, args: &[Word]) -> Option<()> {
    let (mut left, mut given) = (args, false);
    while let Some((first, rest)) = left.split_first().filter(|(w, _)| w.text.starts_with('-')) {
        left = rest;
        match first.text.as_str() {
            "-e" => {
                script(left.split_off_first()?)?;
                given = true;
            }
            "-i" => left.split_off_first()?.text.is_empty().then_some(())?,
            text => {
                let copy = text.strip_prefix("-i.");
                let copies = copy.is_some_and(|c| c.chars().all(|c| c.is_ascii_alphanumeric()));
                let known = |c: char| "nErsu".contains(c);
                (copies || text.chars().skip(1).all(known)).then_some(())?;
            }
        }
    }
    if !given {
        script(left.split_off_first()?)?;
    }
    let option = |w: &Word| w.text.starts_with('-') && w.text != "-";
    (here.files(left) && !left.iter().any(option)).then_some(())
}

fn script(word: &Word) -> Option<()> {
    let mut script = Script { rest: &word.text };
    (!word.glob).then_some(())?;
    loop {
        script.skip("; ");
        if script.rest.is_empty() {
            return Some(());
        }
        script.command()?;
    }
}

struct Script<'a> {
    rest: &'a str,
}

impl Script<'_> {
    fn next(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next();
        self.rest = chars.as_str();
        c
    }

    fn skip(&mut self, set: &str) {
        self.rest = self.rest.trim_start_matches(|c| set.contains(c));
    }

    fn part(&mut self, end: char) -> Option<()> {
        loop {
            match self.next()? {
                '\\' => {
                    self.next()?;
                }
                c if c == end => return Some(()),
                '[' => {
                    let set = self.rest.strip_prefix('^').unwrap_or(self.rest);
                    let first = self.rest.len() - set.len() + usize::from(set.starts_with(']'));
                    let close = first + self.rest.get(first..)?.find(']')?;
                    let set = self.rest.get(..close)?;
                    (!set.contains([end, '\\', '['])).then_some(())?;
                    self.rest = self.rest.get(close + 1..)?;
                }
                _ => {}
            }
        }
    }

    fn command(&mut self) -> Option<()> {
        self.skip("0123456789$,+~! ");
        while self.rest.starts_with('/') {
            self.next()?;
            self.part('/')?;
            self.skip("0123456789$,+~! I");
        }
        match self.next()? {
            c @ ('s' | 'y') => {
                let end = self
                    .next()
                    .filter(|c| c.is_ascii_punctuation() && *c != '\\')?;
                self.part(end)?;
                self.part(end)?;
                if c == 's' {
                    self.skip("gpiI0123456789");
                }
            }
            '{' | '}' => return Some(()),
            'q' => self.skip("0123456789"),
            'p' | 'd' | 'D' | 'n' | 'N' | 'P' | 'h' | 'H' | 'g' | 'G' | 'x' | '=' => {}
            _ => return None,
        }
        self.skip(" ");
        (self.rest.is_empty() || self.rest.starts_with([';', '}'])).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Word, script};

    fn harmless(text: &str) -> bool {
        let text = text.to_owned();
        script(&Word { text, glob: false }).is_some()
    }

    #[test]
    fn a_sed_script_that_writes_reads_or_runs_a_file_is_not_harmless() {
        for script in [
            "s/a/b/w x",
            "1w /tmp/x",
            "r a",
            "e ls",
            "s/a/b/e",
            "s/a/b/;e",
            "s/[]/]/;a /w /tmp/x",
            "s/[^]/]/;a /w /tmp/x",
            ":a;w /tmp/x",
            "b;w /tmp/x",
            "bx }w /tmp/x",
            "}w /tmp/x",
            "p;1e ls",
            "s/a",
            "/a/,/b/w x",
            "/a/I w x",
            "{w x",
            "a\\",
        ] {
            assert!(!harmless(script), "{script}");
        }
        for script in [
            "s/a/b/g",
            "1,20p",
            "/^fn main/,/^}/p",
            "$!N;s#/a#/b#;P;D",
            "/x/{s/a/b/;d;}",
            "s/a\\/b/c/2p",
            "5q",
            "s/[^]]*]//",
            "/a/,$!d",
            "",
        ] {
            assert!(harmless(script), "{script}");
        }
    }
}
