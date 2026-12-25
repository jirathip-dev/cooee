use super::{
    build::toolchain,
    line::Word,
    options::{Folders, Takes::Files, exact, find, letters},
};
use crate::rules::programs::among;

const TESTS: &str = "test tests __tests__ spec specs e2e";

const FIRST_WORDS: &[(&str, &str)] = &[
    ("biome", "check ci format lint"),
    ("ruff", "check format"),
    ("swiftlint", "lint"),
];

const LETTERS: &str = "\
black: -q -S -v --check --diff --fast --preview --quiet --safe --verbose | -l -t --exclude --include \
    --line-length --target-version
mypy: --check-untyped-defs --explicit-package-bases --ignore-missing-imports --namespace-packages \
    --no-color-output --no-error-summary --no-incremental --pretty --show-error-codes --strict | -m -p \
    --exclude --follow-imports --platform --python-version
pytest: -l -q -s -v -x --co --collect-only --cov --disable-warnings --exitfirst --failed-first --ff \
    --last-failed --lf --new-first --nf --no-cov --no-header --no-summary --quiet --showlocals --stepwise \
    --strict-markers --sw --verbose | -n -r --color --cov-report --deselect --durations --ignore --maxfail \
    --tb --timeout | -k -m
ruff: -q -v --check --diff --exit-zero --fix --no-cache --preview --quiet --statistics --unsafe-fixes \
    --verbose | --exclude --extend-select --ignore --line-length --output-format --select --target-version
rustfmt: -l -q -v --check --quiet --verbose | --edition
shellcheck: --color | -e -f -i -o -s -S --exclude --format --severity --shell
typos: -q -w --diff --hidden --quiet --write-changes | --format";

const EXACT: &str = "\
actionlint: -color -no-color -oneline -verbose -version | | -format -ignore
biome: --apply --changed --colors --fix --no-errors-on-unmatched --staged --unsafe --verbose --write | \
    --diagnostic-level --max-diagnostics --since
clang-format: -i -n --Werror --dry-run --verbose
eslint: --cache --color --fix --fix-dry-run --no-cache --no-color --no-error-on-unmatched-pattern --quiet \
    --report-unused-disable-directives -f=json -f=stylish --format=json --format=stylish | --ext \
    --ignore-pattern --max-warnings
gofmt: -d -e -l -s -w
jest: -b -i -o -u --bail --ci --colors --coverage --detectOpenHandles --findRelatedTests --forceExit --json \
    --listTests --no-cache --no-coverage --onlyChanged --passWithNoTests --runInBand \
    --silent --updateSnapshot --verbose --watchAll | -w --maxWorkers --shard --testPathPattern \
    --testPathPatterns --testTimeout | -t --testNamePattern
oxfmt: --check --list-different --write
oxlint: --deny-warnings --fix --quiet --silent --type-aware | -A -D -f -W --allow --deny --format \
    --max-warnings --threads --warn
prettier: -c -l -u -w --cache --check --ignore-unknown --list-different --no-color \
    --no-error-on-unmatched-pattern --no-semi --single-quote --write | --end-of-line --log-level --loglevel \
    --print-width --stdin-filepath --tab-width
pyright: --outputjson --stats --verbose --warnings | --level --pythonplatform --pythonversion
stylelint: -q --allow-empty-input --cache --color --fix --no-color --quiet | --max-warnings
swiftformat: --dryrun --lint --quiet --strict --verbose
swiftlint: --fix --no-cache --quiet --strict | --reporter
tsc: --diagnostics --extendedDiagnostics --incremental --listFiles --noEmit --noEmitOnError --pretty \
    --skipLibCheck --strict | --jsx --lib --module --moduleResolution --target
vitest: -u --allowOnly --bail --changed --coverage --hideSkippedTests --no-color --no-coverage \
    --no-file-parallelism --passWithNoTests --run --silent --typecheck --update --watch \
    --environment=happy-dom --environment=jsdom --environment=node --pool=forks --pool=threads \
    --reporter=basic --reporter=default --reporter=dot --reporter=json --reporter=verbose | --exclude \
    --maxWorkers --minWorkers --project --retry --shard --testTimeout | -t --testNamePattern | --dir --root";

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    let first = args.first();
    let verbs = FIRST_WORDS.iter().find(|(tool, _)| *tool == name);
    if verbs.is_some_and(|(_, verbs)| !first.is_some_and(|w| among(verbs, &w.text))) {
        return false;
    }
    let taken = verbs.is_some()
        || name == "vitest" && first.is_some_and(|w| w.text == "run")
        || name == "rustfmt" && first.is_some_and(toolchain);
    let args = args.get(usize::from(taken)..).unwrap_or_default();
    let known = find(LETTERS, name).map(letters);
    let read = known
        .or_else(|| find(EXACT, name).map(exact))
        .and_then(|known| here.read(args, known));
    read.is_some_and(|read| {
        let tests = name != "pytest" || read.plain.iter().all(|w| collects(w));
        let other = |w: &&Word| w.text.starts_with('+') || name == "vitest" && w.text == "init";
        tests && !read.plain.iter().any(other) && Files.fit(&read)
    })
}

pub(super) fn script_takes(here: &Folders<'_>, args: &[Word]) -> bool {
    runs(here, "vitest", args)
}

fn collects(word: &Word) -> bool {
    let file = word.text.split("::").next().unwrap_or_default();
    let code = [".py", ".txt", ".rst"]
        .iter()
        .any(|end| file.ends_with(end));
    !(code || file.contains(['*', '?', '['])) || is_test(file)
}

pub(super) fn is_test(path: &str) -> bool {
    let mut parts = path.split('/').filter(|p| !p.is_empty()).rev();
    let words = parts.next().unwrap_or_default();
    let named = words.split(['.', '-', '_']).any(|w| among(TESTS, w));
    let odd = path.contains("..") || path.contains(['{', '[', '(', '|', '!']);
    !odd && (named || among(TESTS, words) || parts.any(|p| among(TESTS, p)))
}
