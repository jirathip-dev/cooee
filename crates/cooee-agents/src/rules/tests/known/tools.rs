use super::wrong;

const ADDED_UP: &[&str] = &[
    "cd src && make -C .. -C .. test",
    "cd src && tar cf a.tar -C .. -C .. secret",
    "cd src && tar cf a.tar -C .. ../secret",
    "cd src && npm --prefix .. --prefix .. test",
    "cd src && npm --prefix .. test -- ../secret",
    "cd src && npm test -- ../secret",
    "cd src && pnpm -C .. exec eslint ../secret",
    "cd src && go build -C .. ../secret",
    "cd src && go build -C=.. ../secret",
    "cd src && swift build --package-path .. --scratch-path ../x",
    "cd src && npx vitest run --root .. --outputFile ../x",
    "cd src && git -C .. -C .. status",
];

const CONTENTS: &[&str] = &[
    "for f in $(git show --name-only --format= HEAD:list); do cat $f; done",
    "git show --name-only --format= HEAD:list | xargs cat",
    "git show --name-only --format= :list | xargs cat",
    "git show --name-only --format= v1 | xargs cat",
    "git show --name-only --format= 90e7db2 | xargs cat",
    "x=HEAD:list; git show --name-only --format= $x | xargs cat",
    "git show --name-only --format= HEAD v1 -- src | xargs cat",
];

const CHOSEN: &[&str] = &[
    "cargo +/tmp/evil build",
    "cargo +./evil build",
    "cargo +.. build",
    "cargo + build",
    "cargo +$x build",
    "rustfmt +/tmp/evil a.rs",
    "cargo nextest run --tool-config-file a:./x",
    "cargo nextest run --archive-file x.tar.zst",
    "cargo nextest run --binaries-metadata x.json --cargo-metadata y.json",
    "actionlint --shellcheck=./x a.yml",
    "actionlint -shellcheck=./x a.yml",
    "actionlint --pyflakes ./x a.yml",
    "pyright --pythonpath ./x src",
    "pyright --pythonpath=./x src",
    "mypy --python-executable ./x src",
    "pytest -o addopts=--basetemp=src",
    "pytest -vo addopts=--basetemp=src",
    "npx eslint -c deploy.js src",
    "npx eslint -f ./deploy.js src",
    "npx eslint -f./deploy.js src",
    "npx eslint --rulesdir rules src",
    "npx prettier --plugin=./deploy.js a.ts",
    "npx prettier --plugin deploy.js a.ts",
    "npx jest --globalSetup ./deploy.js",
    "npx jest --global-setup=./deploy.js",
    "npx vitest run --config deploy.ts",
    "npx vitest run --typecheck.checker=./x",
    "npx vitest run --reporter ./deploy.ts",
    "npm test -- --globalSetup=./deploy.js",
    "pnpm test --config deploy.js",
    "clang-format -i --files=list",
    "typos --file-list list",
];

const LOST: &[&str] = &[
    "pytest --basetemp=src",
    "pytest --basetemp src",
    "python3 -m pytest --basetemp=src",
    "jest --clearCache --cacheDirectory=src",
    "jest --clear-cache --cache-directory src",
    "npm test -- --clearCache --cacheDirectory=src",
    "npx vitest run --coverage --coverage.reportsDirectory=src",
    "cargo clean --target-dir src",
    "git apply x.patch",
    "git apply --index x.patch",
    "git apply --exclude --check x.patch",
    "git apply -- --check",
    "git diff | git apply -R",
    "git apply x.patch <<'EOF'\nharmless\nEOF",
    "git apply <<'EOF'\ndiff --git a/u b/u\ndeleted file mode 100644\n--- a/u\n+++ /dev/null\n@@ -1 +0,0 @@\n-a\nEOF",
    "git apply - <<'EOF'\n--- a/u\n+++ /dev/null\n@@ -1 +0,0 @@\n-a\nEOF",
    "git apply <<'EOF'\n--- a/u\n+++ b/u\t1970-01-01 00:00:00 +0000\n@@ -1 +0,0 @@\n-a\nEOF",
    "git apply -R <<'EOF'\ndiff --git a/u b/u\nnew file mode 100644\n--- /dev/null\n+++ b/u\n@@ -0,0 +1 @@\n+a\nEOF",
    "git apply <<'EOF'\ndiff --git a/l b/l\nnew file mode 120000\n--- /dev/null\n+++ b/l\n@@ -0,0 +1 @@\n+/etc\nEOF",
];

const SCRIPTS: &[&str] = &[
    "node --test scripts/build.mjs",
    "node --test scripts",
    "node --test tests/../scripts/build.mjs",
    "node --test 'scripts/*.mjs'",
    "node --test '{scripts/build.mjs,a.test.js}'",
    "node --test 'scripts/[b.test.]uild.mjs'",
    "node --test --check scripts/build.mjs",
    "node --test a.test.mjs scripts/build.mjs",
    "node --test $x",
    "x=scripts/build.mjs; node --test $x",
    "ls | xargs node --test",
    "find scripts -exec node --test {} \\;",
    "pytest build.py",
    "python3 -m pytest build.py",
    "pytest build.py::main",
    "pytest -x build.py",
    "pytest tests/../build.py",
    "pytest src/*.py",
    "pytest src/build.p[y]",
    "pytest notes.txt",
    "x=build.py; pytest $x",
    "find . -name '*.py' | xargs pytest",
    "pytest -p build",
    "pytest -pbuild",
    "pytest -xp build",
    "pytest --pyargs build",
    "pytest --doctest-modules src",
    "bun test ./scripts/build.mjs",
    "bun test --preload build.mjs",
    "bun test -r ./build.mjs",
    "npx jest --testMatch '**/build.mjs'",
    "npx jest --testRegex build",
    "npx jest --projects ./deploy.js",
];

const STILL_FINE: &[&str] = &[
    "node --test",
    "node --test test/",
    "node --test src/a.test.mjs tests/b.mjs",
    "node --test 'src/**/*.test.js'",
    "node --check scripts/build.mjs",
    "pytest tests",
    "pytest src/app -q",
    "pytest tests/test_a.py::test_b",
    "pytest src/a_test.py",
    "pytest -k build.py tests",
    "bun test",
    "bun test a.test.ts",
    "bun test ./src/a.test.ts",
    "make -C web test",
    "make -C web -C app test",
    "cd src && make -C .. test",
    "tar czf a.tgz -C src .",
    "cd src && tar cf a.tar -C .. Cargo.toml",
    "npm --prefix web test",
    "cd web && npm test",
    "pnpm -C web exec eslint src",
    "go build -C web ./...",
    "swift test --package-path web",
    "npx vitest run --root web",
    "cargo +nightly-2026-01-01 build",
    "cargo +1.90.0 test",
    "rustfmt +nightly a.rs",
    "cargo clean -p a",
    "cargo nextest run --profile ci",
    "actionlint -format '{{json .}}' a.yml",
    "actionlint .github/workflows/ci.yml",
    "pytest -x -q --tb=short -k 'a or b' tests",
    "npx eslint --format json --ext .ts,.tsx src",
    "npx vitest run --reporter=verbose --environment jsdom src/a.test.ts",
    "npx jest --ci --coverage src",
    "npm test -- --reporter=dot src/a.test.ts",
    "git apply --stat x.patch",
    "git apply x.patch --check",
    "git apply --cached x.patch",
];

#[test]
fn folder_options_add_up() {
    assert_eq!(wrong(ADDED_UP, true), Vec::<String>::new());
}

#[test]
fn what_a_file_or_a_tag_says_isnt_a_list_of_names() {
    assert_eq!(wrong(CONTENTS, true), Vec::<String>::new());
}

#[test]
fn an_option_that_picks_what_to_run_asks() {
    assert_eq!(wrong(CHOSEN, true), Vec::<String>::new());
}

#[test]
fn a_test_runner_given_a_plain_script_asks() {
    assert_eq!(wrong(SCRIPTS, true), Vec::<String>::new());
}

#[test]
fn a_tool_that_clears_a_folder_or_deletes_a_file_asks() {
    assert_eq!(wrong(LOST, true), Vec::<String>::new());
}

#[test]
fn everyday_tools_and_patches_still_run_alone() {
    assert_eq!(wrong(STILL_FINE, false), Vec::<String>::new());
}
