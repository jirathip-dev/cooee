use super::{
    line::Word,
    options::{Folders, Takes::Files, exact, letters},
};
use crate::rules::programs::among;

const TASKS: &str = "\
    test tests build check lint format fmt typecheck type-check unit e2e coverage verify docs clean compile \
    validate all";

const MODES: &str =
    "watch ci unit e2e integration check fix all types js ts css prod dev web app coverage fast";

const CARGO_DOES: &str =
    "b bench build c check clean clippy d doc fmt metadata nextest t test tree";

const CARGO: &str = "\
    -d -i -q -r -v --all --all-features --all-targets --benches --bins --check --doc --duplicates --examples \
    --frozen --invert --keep-going --lib --locked --no-capture --no-dedupe --no-default-features \
    --no-deps --no-fail-fast --no-run --offline --quiet --release --tests --verbose --workspace | -e -F \
    -j -p --bench --bin --color --depth --edges --example --exclude --failure-output --features \
    --final-status-level --format-version --jobs --message-format --no-tests --package --partition \
    --prefix --profile --retries --run-ignored --status-level --success-output --target --test \
    --test-threads | -E --filterset";

const AFTER_CARGO: &str = "\
bench nextest t test: -q --exact --ignored --include-ignored --list --nocapture --no-capture --quiet \
    --show-output | --color --format --skip --test-threads
clippy: --no-deps | -A -D -F -W --allow --deny --forbid --warn
fmt: -l -q -v --check --quiet --verbose | --edition";

const MAKE: &str = "-B -j -k -n -s --dry-run --list --silent | | | -C";

const SWIFT: &str = "\
    -q -v --build-tests --disable-swift-testing --disable-xctest --enable-code-coverage \
    --enable-swift-testing --enable-xctest --no-parallel --parallel --quiet --show-bin-path --skip-build \
    --verbose | -c -j --arch --configuration --jobs --num-workers --product --target | --filter --skip | \
    --package-path";

const SWIFT_FORMAT: &str =
    "-i -p -r -s --in-place --parallel --recursive --strict | --assume-filename";

const GO: &str = "\
    -a -cover -json -race -short -v -x | -count -cpu -o -p -parallel -tags -timeout | -bench -f -run | -C";

const XCODE: &str = "\
    -json -list -quiet -showBuildSettings -showsdks -version | -arch -configuration -derivedDataPath -jobs \
    -project -resultBundlePath -scheme -sdk -workspace | -destination";

const XCODE_DOES: &str = "analyze build build-for-testing clean test test-without-building";

const XCODE_SETS: &str =
    "ARCHS CODE_SIGNING_ALLOWED CODE_SIGNING_REQUIRED CODE_SIGN_IDENTITY ONLY_ACTIVE_ARCH";

pub(super) fn runs(here: &Folders<'_>, name: &str, args: &[Word]) -> bool {
    let verb = args.first().map_or("", |w| w.text.as_str());
    let after = args.get(1..).unwrap_or_default();
    match name {
        "cargo" => cargo(here, args).is_some(),
        "just" | "make" => {
            let read = here.read(args, letters(MAKE));
            read.is_some_and(|read| read.plain.iter().all(|w| task(&w.text)))
        }
        "swift" if matches!(verb, "build" | "test") => here.allows(after, &Files, exact(SWIFT)),
        "swift" if verb == "format" => here.allows(after, &Files, exact(SWIFT_FORMAT)),
        "go" if among("build test vet fmt list version", verb) => {
            here.allows(after, &Files, exact(GO))
        }
        "xcodebuild" => xcode(here, args),
        _ => false,
    }
}

pub(super) fn toolchain(word: &Word) -> bool {
    let name = word.text.strip_prefix('+').unwrap_or_default();
    let known = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    !word.glob && name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(known)
}

fn cargo(here: &Folders<'_>, args: &[Word]) -> Option<()> {
    let args = args.get(usize::from(args.first().is_some_and(toolchain))..)?;
    let global = letters("-q --frozen --locked --offline --quiet");
    let (verb, mut args) = here.lead(args, global)?.words.split_first()?;
    let verb = verb.text.as_str();
    if verb == "nextest" {
        let (task, rest) = args.split_first()?;
        matches!(task.text.as_str(), "list" | "run").then_some(())?;
        args = rest;
    }
    let split = args.iter().position(|w| w.text == "--");
    let (own, after) = args.split_at_checked(split.unwrap_or(args.len()))?;
    let after = after.get(1..).unwrap_or_default();
    let builds_for = |w: &Word| w.text.contains(".json");
    let fine = among(CARGO_DOES, verb)
        && !own.iter().any(builds_for)
        && here.allows(own, &Files, letters(CARGO))
        && (after.is_empty() || here.knows(AFTER_CARGO, &Files, verb, after));
    fine.then_some(())
}

pub(super) fn task(text: &str) -> bool {
    let mut parts = text.split([':', '-']);
    let first = parts.next().unwrap_or_default();
    let known = among(TASKS, first) && parts.all(|p| among(MODES, p) || among(TASKS, p));
    known || among(TASKS, text)
}

fn xcode(here: &Folders<'_>, args: &[Word]) -> bool {
    let picks = |text: &str| {
        let picked = text.strip_prefix("-only-testing:");
        picked
            .or_else(|| text.strip_prefix("-skip-testing:"))
            .is_some_and(|name| here.holds(name))
    };
    let does = |w: &&Word| {
        let set = w.text.split_once('=');
        among(XCODE_DOES, &w.text)
            || set.is_some_and(|(name, value)| among(XCODE_SETS, name) && here.holds(value))
    };
    let split = args
        .iter()
        .position(|w| picks(&w.text))
        .unwrap_or(args.len());
    let (before, after) = args.split_at(split);
    let after = after.get(1..).unwrap_or_default();
    let own = here
        .read(before, exact(XCODE))
        .is_some_and(|read| read.plain.iter().all(does));
    own && (after.is_empty() || xcode(here, after))
}
