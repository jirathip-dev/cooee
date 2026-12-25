const MOST_BYTES: usize = 4096;

const REDIRECTS: [&str; 3] = ["2>/dev/null", ">/dev/null", "2>&1"];

#[derive(Debug)]
pub(super) struct Word {
    pub(super) text: String,
    pub(super) glob: bool,
}

#[derive(Debug)]
pub(super) struct Command {
    pub(super) text: String,
    pub(super) words: Vec<Word>,
}

pub(super) type Pipe = Vec<Command>;

pub(super) type List = Vec<Pipe>;

struct Reader<'a> {
    rest: &'a str,
}

pub(super) fn read(line: &str) -> Option<Vec<List>> {
    let plain = line.len() <= MOST_BYTES && line.bytes().all(|b| (b' '..=b'~').contains(&b));
    plain.then_some(())?;
    let mut reader = Reader { rest: line };
    let mut lists = Vec::new();
    loop {
        let mut list = vec![vec![reader.command()?]];
        loop {
            if reader.eat("&&") {
                list.push(vec![reader.command()?]);
            } else if reader.eat("|") {
                list.last_mut()?.push(reader.command()?);
            } else {
                break;
            }
        }
        lists.push(list);
        if reader.rest.is_empty() {
            return Some(lists);
        }
        reader.eat(";").then_some(())?;
    }
}

fn edge(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with([' ', ';', '&', '|'])
}

fn globs(text: &str) -> bool {
    let Some((first, rest)) = text.split_once('/') else {
        return false;
    };
    let name = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
    let bare = first.strip_prefix('.').unwrap_or(first);
    let folder = bare.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
    let climbs = |part: &str| part == ".." || part.starts_with('.') && part.contains(['*', '?']);
    (first == "." || folder && first.chars().all(name)) && !rest.split('/').any(climbs)
}

impl Reader<'_> {
    fn eat(&mut self, text: &str) -> bool {
        let rest = self.rest.strip_prefix(text);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn command(&mut self) -> Option<Command> {
        let mut words: Vec<Word> = Vec::new();
        let mut text = String::new();
        loop {
            self.rest = self.rest.trim_start_matches(' ');
            if self.redirect() {
                continue;
            }
            if edge(self.rest) {
                break;
            }
            let from = self.rest;
            words.push(self.word()?);
            let read = from.len() - self.rest.len();
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(from.get(..read)?);
        }
        let assigns = words.first()?.text.contains('=');
        (!assigns).then_some(Command { text, words })
    }

    fn redirect(&mut self) -> bool {
        let after = REDIRECTS.iter().find_map(|r| self.rest.strip_prefix(r));
        let after = after.filter(|rest| edge(rest));
        self.rest = after.unwrap_or(self.rest);
        after.is_some()
    }

    fn word(&mut self) -> Option<Word> {
        let (mut text, mut glob, mut quoted) = (String::new(), false, false);
        while !edge(self.rest) {
            let mut chars = self.rest.chars();
            let c = chars.next()?;
            self.rest = chars.as_str();
            match c {
                '\'' | '"' => {
                    let (inside, after) = self.rest.split_once(c)?;
                    let expands = c == '"' && inside.contains(['$', '`', '\\', '!']);
                    (!expands).then_some(())?;
                    text.push_str(inside);
                    (self.rest, quoted) = (after, true);
                }
                c if c.is_ascii_alphanumeric() || "_./:=@%+,-*?".contains(c) => {
                    glob |= matches!(c, '*' | '?');
                    text.push(c);
                }
                _ => return None,
            }
        }
        let fine = !text.starts_with('=') && (!glob || !quoted && globs(&text));
        fine.then_some(Word { text, glob })
    }
}
