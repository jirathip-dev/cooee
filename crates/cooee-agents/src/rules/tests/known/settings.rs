use super::wrong;

const NAMES_A_FILE: &[(&str, &str)] = &[
    ("actionlint", "-config-file --config-file"),
    ("biome check", "--config-path"),
    ("black src", "--config"),
    ("cargo build", "--config --manifest-path -Z"),
    ("cargo fmt --", "--config --config-path"),
    (
        "cargo nextest run",
        "--config-file --tool-config-file --user-config-file",
    ),
    ("clang-format", "--style -style --files"),
    ("cp a", "--config"),
    ("git", "-c --config-env --git-dir --work-tree --exec-path"),
    ("git commit", "-t --template --gpg-sign"),
    ("git config --get", "-f --file --blob"),
    ("git diff", "-O --output --ext-diff"),
    ("go build", "-modfile -overlay -toolexec -vettool"),
    (
        "jest",
        "-c --config --projects --globalSetup --setupFiles --transform --runner --env --runTestsByPath",
    ),
    ("make", "-f --file --makefile -I --include-dir --eval -E"),
    (
        "mypy src",
        "--config-file --custom-typeshed-dir --python-executable",
    ),
    (
        "npm test",
        "--userconfig --globalconfig --script-shell --node-options",
    ),
    (
        "npx eslint src",
        "-c --config --plugin --rulesdir --resolve-plugins-relative-to --parser --ignore-path",
    ),
    (
        "npx prettier a.ts",
        "--config --plugin --plugin-search-dir --ignore-path --config-path",
    ),
    (
        "npx stylelint a.css",
        "-c --config --custom-syntax --custom-formatter --config-basedir",
    ),
    ("npx tsc", "-p --project -b --build --plugins --init"),
    (
        "npx vitest run",
        "-c --config --globals --reporter --environment --workspace",
    ),
    ("oxlint", "-c --config --tsconfig --js-plugins"),
    ("pnpm test", "--config --script-shell"),
    ("pyright", "-p --project --pythonpath --venvpath"),
    (
        "pytest tests",
        "-c --config-file -p -o --override-ini --rootdir --confcutdir -W --cov-config",
    ),
    ("python3 -m mypy src", "--config-file"),
    ("python3 -m pytest tests", "-c -p"),
    ("rg a", "--ignore-file --pre --type-add -f --file"),
    ("ruff check", "--config"),
    ("rustfmt a.rs", "--config --config-path"),
    (
        "shellcheck a.sh",
        "--rcfile -P --source-path -x --external-sources",
    ),
    (
        "swift build",
        "--sdk --toolchain --destination --config-path -Xswiftc -Xcc",
    ),
    ("swift format lint", "--configuration"),
    ("swiftformat src", "--config --baseconfig --filelist"),
    ("swiftlint lint", "--config --plugins"),
    ("typos", "-c --config --file-list"),
    (
        "xcodebuild build",
        "-xcconfig -toolchain -exportOptionsPlist -testPlan -xctestrun",
    ),
];

const REPORTED: &[&str] = &[
    "mypy --config-file evil.ini src",
    "mypy --config-file=evil.ini src",
    "pytest -c evil.ini tests",
    "pytest -cevil.ini tests",
    "pytest -qc evil.ini tests",
    "npx jest -wc ./evil.js",
    "npx vitest run -tc ./evil.ts",
    "npx vitest init",
    "npm test -- init",
    "cargo build --target evil.json",
    "cargo build --target=./evil.json",
    "rustfmt +./evil a.rs",
    "go build -overlay evil.json .",
];

#[test]
fn an_option_that_names_a_config_or_plugin_file_asks_for_every_tool() {
    let each = |(command, options): &(&str, &str)| {
        let spell = |option: &str| {
            let (apart, glued) = (format!("{option} evil"), format!("{option}=evil"));
            [apart, glued].map(|option| format!("{command} {option}"))
        };
        options.split(' ').flat_map(spell).collect::<Vec<_>>()
    };
    let lines: Vec<String> = NAMES_A_FILE.iter().flat_map(each).collect();
    let mut lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    lines.extend(REPORTED);
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}
