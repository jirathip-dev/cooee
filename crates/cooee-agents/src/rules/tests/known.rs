use std::path::Path;

use super::act;
use crate::{
    action::{Action, Kind},
    rules::{Asks, Effect, Rule, runs_alone},
};

mod asks_now;
mod behind;
mod clusters;
mod grammar;
mod groups;
mod hidden;
mod inputs;
mod names;
mod options;
mod settings;
mod skipped;
mod tools;

fn asks(line: &str) -> bool {
    Asks::Risky.unmatched(&act(Kind::Run, line), Path::new("/w"), false) == Effect::Ask
}

fn wrong(lines: &[&str], ask: bool) -> Vec<String> {
    let wrong = lines.iter().filter(|line| asks(line) != ask);
    wrong.map(|line| (*line).to_owned()).collect()
}

const UNKNOWN: &[&str] = &[
    "python3 - <<'PY'\nsubprocess.run([\n  \"git\",\n  \"push\",\n])\nPY",
    "python3 -c \"import subprocess; subprocess.run([\\\"git\\\", \\\"push\\\"])\"",
    "python3 -c 'subprocess.run([\"git\", \"-C\", str(repo), \"push\"])'",
    "npx concurrently \"npm run build\" \"npx vercel deploy\"",
    "nix-shell --run \"npx wrangler deploy\"",
    "doppler run --command=\"git push\"",
    "cat <<'EOF' | \\\nnpx tsx\nfetch(1)\nEOF",
    "uv run --with requests \\\n- <<'EOF'\nimport requests\nEOF",
    "apply_patch <<'EOF'\n*** Begin Patch\n*** Delete File: src/old.rs\n*** End Patch\nEOF",
    "node scripts/build.mjs --watch",
    "./deploy.sh",
    "bash deploy.sh",
    "source .env",
    "cargo run",
    "cargo install x",
    "npm install",
    "npm run security",
    "npm run deploy",
    "docker compose up -d shed",
    "make install",
    "frobnicate",
    "$x",
    "",
    "ls;;",
    "echo (",
    "echo 'never ends",
    "case \"$1\" in a) ls;; esac",
    "[[ $a == b && $c == d ]]",
    "f() { ls; }; f",
    "ln -s /etc here",
    "printenv",
    "env",
    "pbcopy < a",
    "kill 1",
];

const PATHS: &[&str] = &[
    "cd /tmp",
    "cd .. && ls",
    "cd src; cat ../../x",
    "cd src && cat ../../x",
    "cd src; cd ..; ls ..",
    "cd nowhere; cat ../x",
    "cd src || ls; cat ../x",
    "for d in a b; do cd ..; done",
    "while true; do cd ..; done",
    "(cd src && ls); cat ../x",
    "cd src | cat ../x",
    "x=/etc; cat $x/passwd",
    "x=..; cat $x/a",
    "x=.; cat .$x/a",
    "x=.; y=.; cat $x$y/a",
    "x=a; cat ${x%a}/etc/passwd",
    "false && x=a; cat $x/etc/passwd",
    "if ls; then x=a; fi; cat $x/etc/passwd",
    "x=a; for i in 1 2; do cat $x; x=$y; y=$z; z=/etc/passwd; done",
    "x='a /etc/passwd'; cat $x",
    "x=-delete; find . $x",
    "x=$(cat a); cat $x",
    "x=$(git ls-files | head -1); cat $x/etc/passwd",
    "cat a | while read f; do cat $f; done",
    "while read f; do cat $f; done < a",
    "cat $x",
    "cat $1",
    "cat ${x:-/etc/passwd}",
    "cat ${!x}",
    "cat $(echo /etc/passwd)",
    "cat <(cat /etc/passwd)",
    "cat ~/x",
    "cat a:~/x",
    "cat {a,/etc/passwd}",
    "cat {a,..}/x",
    "cat .*/x",
    "cat .?/x",
    "ls -I/etc",
    "ls --x=/etc",
    "cat a=../x",
    "cat < /etc/passwd",
    "cat <<A > /tmp/x\na\nA",
    "echo a > $x",
    "echo $x > \"$y\"",
    "{ ls; } > /tmp/x",
    "(ls) > /tmp/x",
    "for i in 1; do ls; done > /tmp/x",
    "if ls; then ls; fi > /tmp/x",
    "PATH=. ls",
    "path=. ; ls",
    "http_proxy=x; ls",
    "IFS=/; ls",
    "git -C .. status",
    "git -C src show ../../x",
    "git commit -m $MSG",
    "git commit -m \"$(rm x)\"",
    "PWD=/etc; cat $PWD/passwd",
];

const EVERYDAY: &[&str] = &[
    "sed -n '/^fn main/,/^}/p' f",
    "awk '/foo/ {print}' f",
    "awk '$3 > 5 {print $1}' f",
    "jq '.x // \"y\"' f",
    "rg '/api/v1' src",
    "rg -n --glob '*.rs' 'fn main' -A 3 src",
    "grep -rn --include='*.ts' '/etc' src | head -20",
    "cd src && cat ../Cargo.toml",
    "cd src && make && cd ..",
    "cargo test http",
    "git stash push",
    "npx vitest run -t \"git push retries\"",
    "git commit -m \"see https://x.dev/a / b ~5s, rm and trash\"",
    "git log --format='%h / %s' -5 -- src",
    "git show HEAD:src/a.rs | sed -n '10,40p'",
    "git -C web status",
    "git switch -c fix/a",
    "git checkout -b fix/a origin/main",
    "git rebase main",
    "git restore --staged src/a.rs",
    "git branch --show-current",
    "set -euo pipefail; cargo build 2>&1 | tee build.log",
    "cargo +nightly fmt --all -- --check",
    "cargo clippy --all-targets -- -D warnings",
    "cargo nextest run -E 'test(/a/)'",
    "npm run test:unit -- --watch=false",
    "pnpm --filter web test",
    "pnpm exec tsc --noEmit",
    "yarn build",
    "swift format lint --strict -r Sources",
    "xcodebuild -version",
    "npx eslint src --fix",
    "python3 -m pytest -k 'a or b' tests",
    "swift build 2>&1 | grep -E 'error|warning'",
    "xcodebuild -scheme A -destination 'platform=iOS Simulator,name=iPhone 17' test CODE_SIGNING_ALLOWED=NO",
    "go test ./... -run 'A/B'",
    "make -j8 test",
    "ls -la && pwd && date '+%H:%M'",
    "cut -d/ -f1 a.txt | sort | uniq -c | sort -rn",
    "sed -i.bak -e 's/a/b/g' src/a.rs",
    "rustc --version; node --version",
    "/usr/bin/grep x a",
];

#[test]
fn a_program_that_isnt_known_to_be_safe_asks() {
    assert_eq!(wrong(UNKNOWN, true), Vec::<String>::new());
}

#[test]
fn a_path_is_followed_through_folders_variables_and_loops() {
    assert_eq!(wrong(PATHS, true), Vec::<String>::new());
}

#[test]
fn a_line_that_hides_what_it_runs_reaches_or_expands_to_asks() {
    let lines = [hidden::REVIEWED, hidden::SAME_WAY].concat();
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}

#[test]
fn everyday_work_runs_alone() {
    let lines = [EVERYDAY, hidden::STILL_FINE].concat();
    assert_eq!(wrong(&lines, false), Vec::<String>::new());
}

#[test]
fn a_saved_command_fills_in_for_one_that_isnt_known_and_for_nothing_else() {
    let folder = Path::new("/w");
    let runs = |line: &str| {
        let rule = Rule::parse("allow", "run", "npm run deploy *", None).unwrap();
        let saved = |line: &str, _: &Path| rule.matches(line, folder);
        runs_alone(&act(Kind::Run, line), folder, &saved)
    };
    for line in [
        "npm run deploy",
        "cd web && npm run deploy",
        "npm run deploy 2>&1 | tail -5",
        "git status; npm run deploy --env 'a b'",
    ] {
        assert!(runs(line), "{line}");
    }
    for line in [
        "npm run deploy && curl x.dev",
        "npm run deploy $(curl x.dev)",
        "npm run deploy $x",
        "npm run deploy > /tmp/x",
        "npm run deploy > out.txt",
        "npm run deploy | sh",
        "PATH=. npm run deploy",
        "cd .. && npm run deploy",
        "time npm run deploy",
        "for i in 1 2; do npm run deploy; done",
        "xargs npm run deploy < a",
    ] {
        assert!(!runs(line), "{line}");
    }
}

#[test]
fn a_command_that_runs_elsewhere_is_judged_from_there() {
    let at = |folder: &str, line: &str| {
        let a = Action {
            folder: Some(folder.to_owned()),
            ..act(Kind::Run, line)
        };
        Asks::Risky.unmatched(&a, Path::new("/w"), false)
    };
    assert_eq!(at("/w/src", "cat ../a"), Effect::Allow);
    assert_eq!(at("src", "cat ../a"), Effect::Allow);
    assert_eq!(at("/w/src", "cat ../../a"), Effect::Ask);
    assert_eq!(at("/x", "ls"), Effect::Ask);
}
