use std::{collections::BTreeSet, path::Path};

use super::{
    build, files, find, git,
    line::{Command, Word, read},
    options::Folders,
    scripts, search, sed, text, tools,
};
use crate::rules::{
    programs::{among, installed},
    rule::settled,
};

const TELLS_VERSION: &str = "\
    bash bun cargo clang cmake deno docker eslint gh git go java jq just make node npm npx pnpm prettier \
    pytest python python3 rg ruby ruff rustc rustfmt rustup swift tsc uv yarn zsh";

pub(crate) type Saved<'a> = &'a dyn Fn(&str, &Path) -> bool;

pub(super) fn safe(line: &str, space: &Path, at: &Path, saved: Saved<'_>) -> bool {
    walk(line, space, at, saved).is_some()
}

fn walk(line: &str, space: &Path, at: &Path, saved: Saved<'_>) -> Option<()> {
    let mut all = Folders {
        space,
        at: BTreeSet::from([settled(at)]),
    };
    for list in read(line)? {
        let mut here = all.clone();
        for pipe in list {
            let is_cd = |c: &Command| c.words.first().is_some_and(|w| w.text == "cd");
            if pipe.iter().any(is_cd) {
                here = here.enter(folder(&pipe)?)?;
                all = all.with(&here)?;
                continue;
            }
            let fine =
                |c: &Command| known(&here, &c.words) || here.at.iter().all(|at| saved(&c.text, at));
            pipe.iter().all(fine).then_some(())?;
        }
    }
    Some(())
}

fn folder(pipe: &[Command]) -> Option<&Word> {
    let [only] = pipe else { return None };
    let [_, to] = &only.words[..] else {
        return None;
    };
    let plain = !to.glob && !to.text.is_empty() && !to.text.starts_with(['-', '+']);
    plain.then_some(to)
}

pub(super) fn known(here: &Folders<'_>, words: &[Word]) -> bool {
    let Some((first, args)) = words.split_first() else {
        return false;
    };
    let Some(name) = installed(&first.text).filter(|_| !first.glob) else {
        return false;
    };
    let version = matches!(args, [only] if only.text == "--version");
    version && among(TELLS_VERSION, name)
        || files::runs(here, name, args)
        || text::runs(here, name, args)
        || search::runs(here, name, args)
        || name == "find" && find::runs(here, args)
        || name == "sed" && sed::runs(here, args)
        || name == "git" && git::runs(here, args)
        || build::runs(here, name, args)
        || tools::runs(here, name, args)
        || scripts::runs(here, name, args)
}
