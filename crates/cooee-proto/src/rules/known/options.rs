use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use super::line::Word;
use crate::rules::{programs::among, rule::settled};

const MOST_FOLDERS: usize = 8;

#[derive(Clone)]
pub(super) struct Folders<'a> {
    pub(super) space: &'a Path,
    pub(super) at: BTreeSet<PathBuf>,
}

#[derive(Clone, Copy)]
pub(super) struct Options {
    flags: &'static str,
    paths: &'static str,
    texts: &'static str,
    moves: &'static str,
    joins: bool,
}

pub(super) enum Takes {
    Nothing,
    Files,
    Text,
}

pub(super) struct Read<'a> {
    pub(super) here: Folders<'a>,
    pub(super) names: Vec<String>,
    pub(super) words: &'a [Word],
    pub(super) plain: Vec<&'a Word>,
}

struct Reader<'a> {
    known: Options,
    left: &'a [Word],
    inside: Vec<&'a str>,
    read: Read<'a>,
}

pub(super) fn letters(row: &'static str) -> Options {
    let joins = true;
    Options {
        joins,
        ..exact(row)
    }
}

pub(super) fn exact(row: &'static str) -> Options {
    let mut parts = row.split('|').map(str::trim);
    let mut part = || parts.next().unwrap_or_default();
    Options {
        flags: part(),
        paths: part(),
        texts: part(),
        moves: part(),
        joins: false,
    }
}

pub(super) fn find(table: &'static str, name: &str) -> Option<&'static str> {
    let rows = table.lines().filter_map(|line| line.split_once(':'));
    let mut rows = rows.filter(|(names, _)| among(names, name));
    rows.next().map(|(_, row)| row)
}

fn like_an_option(text: &str) -> bool {
    let named = |rest: &str| rest.starts_with(|c: char| c == '-' || c.is_ascii_alphabetic());
    text.strip_prefix('-').is_some_and(named)
}

impl<'a> Folders<'a> {
    pub(super) fn holds(&self, text: &str) -> bool {
        let inside = |part: &str| {
            let inside = |at: &PathBuf| settled(&at.join(part)).starts_with(self.space);
            !part.starts_with('~') && self.at.iter().all(inside)
        };
        inside(text) && text.split(['=', ':', ',']).all(inside)
    }

    pub(super) fn enter(&self, to: &Word) -> Option<Self> {
        self.holds(&to.text).then(|| Self {
            space: self.space,
            at: self
                .at
                .iter()
                .map(|at| settled(&at.join(&to.text)))
                .collect(),
        })
    }

    pub(super) fn with(&self, more: &Self) -> Option<Self> {
        let at: BTreeSet<_> = self.at.union(&more.at).cloned().collect();
        let space = self.space;
        (at.len() <= MOST_FOLDERS).then_some(Self { space, at })
    }

    pub(super) fn files<'w>(&self, words: impl IntoIterator<Item = &'w Word>) -> bool {
        let file = |w: &Word| !w.text.starts_with('@') && self.holds(&w.text);
        words.into_iter().all(file)
    }

    pub(super) fn read<'w>(&self, args: &'w [Word], known: Options) -> Option<Read<'w>>
    where
        'a: 'w,
    {
        self.reader(args, known).all()
    }

    pub(super) fn lead<'w>(&self, args: &'w [Word], known: Options) -> Option<Read<'w>>
    where
        'a: 'w,
    {
        self.reader(args, known).leading()
    }

    fn reader<'w>(&self, args: &'w [Word], known: Options) -> Reader<'w>
    where
        'a: 'w,
    {
        Reader {
            known,
            left: args,
            inside: Vec::new(),
            read: Read {
                here: self.clone(),
                names: Vec::new(),
                words: args,
                plain: Vec::new(),
            },
        }
    }

    pub(super) fn allows(&self, args: &[Word], takes: &Takes, known: Options) -> bool {
        let read = self.read(args, known);
        read.is_some_and(|read| takes.fit(&read))
    }

    pub(super) fn knows(
        &self,
        table: &'static str,
        takes: &Takes,
        name: &str,
        args: &[Word],
    ) -> bool {
        find(table, name).is_some_and(|row| self.allows(args, takes, letters(row)))
    }
}

impl Takes {
    pub(super) fn fit(&self, read: &Read<'_>) -> bool {
        match self {
            Self::Nothing => read.plain.is_empty(),
            Self::Files => read.files(),
            Self::Text => true,
        }
    }
}

impl Read<'_> {
    pub(super) fn files(&self) -> bool {
        self.here.files(self.plain.iter().copied())
    }

    pub(super) fn has(&self, names: &str) -> bool {
        self.names.iter().any(|n| among(names, n))
    }
}

impl<'a> Reader<'a> {
    fn all(mut self) -> Option<Read<'a>> {
        loop {
            self = self.options()?;
            let Some((word, left)) = self.left.split_first() else {
                return self.done();
            };
            self.left = left;
            if word.text != "--" {
                self.read.plain.push(word);
                continue;
            }
            let hides = |w: &Word| w.text.starts_with('-');
            (!left.iter().any(hides)).then_some(())?;
            self.read.plain.extend(left);
            self.left = &[];
        }
    }

    fn leading(self) -> Option<Read<'a>> {
        self.options()?.done()
    }

    fn done(mut self) -> Option<Read<'a>> {
        self.read.words = self.left;
        let here = &self.read.here;
        let inside = self.inside.iter().all(|text| here.holds(text));
        inside.then_some(self.read)
    }

    fn options(mut self) -> Option<Self> {
        while let Some((word, left)) = self.left.split_first() {
            let text = word.text.as_str();
            if !text.starts_with('-') || matches!(text, "-" | "--") {
                break;
            }
            self.left = left;
            self.option(text)?;
        }
        Some(self)
    }

    fn option(&mut self, text: &'a str) -> Option<()> {
        let known = self.known;
        if let Some((name, value)) = text.split_once('=')
            && (name.starts_with("--") || !known.joins)
        {
            self.read.names.push(name.to_owned());
            if among(known.texts, &format!("{name}=")) || among(known.flags, text) {
                return Some(());
            }
            if among(known.flags, name) {
                self.inside.push(value);
                return Some(());
            }
            return self.value(name, value, true);
        }
        let number = text.bytes().skip(1).all(|b| b.is_ascii_digit());
        if among(known.flags, text) || number && among(known.flags, "-#") {
            self.read.names.push(text.to_owned());
            return Some(());
        }
        if self.takes_value(text) {
            self.read.names.push(text.to_owned());
            return self.next(text);
        }
        (known.joins && !text.starts_with("--")).then_some(())?;
        self.cluster(text)
    }

    fn takes_value(&self, name: &str) -> bool {
        let known = self.known;
        let paired = |flag: &str| flag.split_once('=').is_some_and(|(n, _)| n == name);
        let lists = [known.paths, known.texts, known.moves];
        lists.iter().any(|list| among(list, name)) || known.flags.split(' ').any(paired)
    }

    fn cluster(&mut self, text: &'a str) -> Option<()> {
        for (at, c) in text.char_indices().skip(1) {
            let rest = text.get(at + 1..)?;
            let name = format!("-{c}");
            let flag = among(self.known.flags, &name);
            self.read.names.push(name.clone());
            if !flag && self.takes_value(&name) {
                return if rest.is_empty() {
                    self.next(&name)
                } else {
                    self.value(&name, rest, true)
                };
            }
            flag.then_some(())?;
            if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
                return Some(());
            }
        }
        Some(())
    }

    fn next(&mut self, name: &str) -> Option<()> {
        let (word, left) = self.left.split_first()?;
        self.left = left;
        (!word.glob && !like_an_option(&word.text)).then_some(())?;
        self.value(name, &word.text, false)
    }

    fn value(&mut self, name: &str, value: &'a str, glued: bool) -> Option<()> {
        let known = self.known;
        let first = glued || self.read.plain.is_empty();
        if among(known.flags, &format!("{name}={value}")) || among(known.texts, name) && first {
            return Some(());
        }
        if among(known.moves, name) {
            let here = &self.read.here;
            let to = Word {
                text: value.to_owned(),
                glob: false,
            };
            self.read.here = here.with(&here.enter(&to)?)?;
            return Some(());
        }
        let known = among(known.paths, name) || among(known.texts, name);
        known.then(|| self.inside.push(value))
    }
}
