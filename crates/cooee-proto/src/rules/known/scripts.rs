use super::{
    build::task,
    line::Word,
    options::{Folders, Takes::Files, exact, find},
    tools::{is_test, runs as tool, script_takes},
};
use crate::rules::programs::among;

const NODE_TOOLS: &str = "eslint jest oxfmt oxlint prettier pyright stylelint tsc vitest";

const PYTHON_TOOLS: &str = "black mypy pytest ruff";

const MANAGERS: &str = "\
npm: --if-present --silent --workspaces -s | --workspace -w | | --prefix -C
pnpm: --if-present --recursive --silent --workspace-root -r -s -w | --filter -F | | --dir --prefix -C
yarn: --silent -s | | | --cwd
bun: --silent | --filter -F | | --cwd";

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    let word = |at: usize| args.get(at).map_or("", |w| w.text.as_str());
    let after = |at: usize| args.get(at..).unwrap_or_default();
    match name {
        "npm" | "pnpm" | "yarn" | "bun" => package(here, name, args),
        "npx" | "bunx" => {
            let skip = usize::from(name == "npx" && matches!(word(0), "--no" | "--no-install"));
            node_tool(here, after(skip))
        }
        "node" => node(here, args),
        "python" | "python3" if word(0) == "-m" => {
            let json = exact("--compact --json-lines --no-ensure-ascii --sort-keys | --indent");
            among(PYTHON_TOOLS, word(1)) && tool(here, word(1), after(2))
                || word(1) == "json.tool" && here.allows(after(2), &Files, json)
        }
        _ => false,
    }
}

fn node_tool(here: &Folders<'_>, words: &[Word]) -> bool {
    let Some((first, args)) = words.split_first() else {
        return false;
    };
    among(NODE_TOOLS, &first.text) && tool(here, &first.text, args)
}

fn node(here: &Folders<'_>, args: &[Word]) -> bool {
    let read = here.read(args, exact("--check --test"));
    read.is_some_and(|read| {
        let tests = read.has("--test");
        let named = !tests || read.plain.iter().all(|w| is_test(&w.text));
        (tests || read.has("--check")) && named && read.files()
    })
}

fn package(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    let known = find(MANAGERS, name).map(exact);
    let Some(mut read) = known.and_then(|known| here.lead(args, known)) else {
        return false;
    };
    read.here.at.insert(here.space.to_path_buf());
    let (here, words) = (&read.here, read.words);
    let after = words.get(1..).unwrap_or_default();
    match words.first().map_or("", |w| w.text.as_str()) {
        "run" | "run-script" => script(here, name, after),
        "exec" if name != "npm" => node_tool(here, after),
        verb if name == "yarn" && among(NODE_TOOLS, verb) => node_tool(here, words),
        "test" if name == "bun" => {
            after.iter().all(|w| is_test(&w.text)) && script(here, name, words)
        }
        verb if name != "npm" || verb == "test" => script(here, name, words),
        _ => false,
    }
}

fn script(here: &Folders<'_>, name: &str, words: &[Word]) -> bool {
    let Some((first, args)) = words.split_first() else {
        return false;
    };
    let split = args.iter().position(|w| w.text == "--");
    let (own, passed) = args.split_at(split.unwrap_or(args.len()));
    let own = match find(MANAGERS, name).filter(|_| name == "npm") {
        Some(row) => here.allows(own, &Files, exact(row)),
        None => script_takes(here, own),
    };
    task(&first.text) && own && script_takes(here, passed.get(1..).unwrap_or_default())
}
