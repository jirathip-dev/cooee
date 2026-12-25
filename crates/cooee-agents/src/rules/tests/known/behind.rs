use super::wrong;

const GIT: &str = "-m --message -am --author --date --grep --since --until --after --before -S -G";

const TESTS: &str = "-t --testNamePattern --test-name-pattern";

const HAND_ON: &[&str] = &["pnpm test", "yarn test", "bun run test", "cargo"];

const VERBS: &[(&str, &str, &str)] = &[
    ("git rebase", GIT, "-x ./x|--exec=./x|--exec ./x|-i|-s ./x"),
    (
        "git merge|git cherry-pick|git revert",
        GIT,
        "-s ./x|--strategy=./x|--no-verify|-e",
    ),
    ("git commit", GIT, "--no-verify|-n|-t /etc/passwd"),
    ("git branch|git tag", GIT, "-D|-d|--delete|-M|-f"),
    (
        "git switch|git checkout -b a",
        GIT,
        "-C|-B|-f|--discard-changes",
    ),
    (
        "git reset|git restore --staged",
        GIT,
        "--hard|--merge|--keep|--worktree|-W",
    ),
    (
        "git apply|git add",
        GIT,
        "--unsafe-paths|--build-fake-ancestor=/x|-e|--edit|-i",
    ),
    ("git config --get", GIT, "--unset|--add|--edit"),
    ("git grep", GIT, "-O./x|--open-files-in-pager=./x"),
    (
        "git diff|git log|git show|git blame|git status|git reflog|git shortlog|git stash show",
        GIT,
        "--ext-diff|--textconv|--ext-d|--output=/tmp/x",
    ),
    (
        "npm test|npm run test",
        TESTS,
        "--script-shell=./x|--script-shell ./x|--config=./x",
    ),
    (
        "pnpm test|yarn test|bun run test",
        TESTS,
        "--script-shell=./x|--script-shell ./x|--config=./x",
    ),
    (
        "npm",
        "--prefix -C -w --workspace --filter -F --cwd",
        "--script-shell=./x test|--userconfig=./x test",
    ),
    ("npm|yarn", "--filter -F -r --recursive", "install test"),
    (
        "pnpm",
        "--prefix -C --dir --filter -F -w --cwd",
        "--script-shell=./x test|--config.script-shell=./x test",
    ),
    (
        "npx vitest|pnpm exec jest",
        TESTS,
        "--open|--init|--config=/x",
    ),
    (
        "pytest|python3 -m pytest",
        "-k -m",
        "--pastebin=all|--paste all|-c /x",
    ),
    (
        "swift test|swift build",
        "--filter --skip",
        "--disable-sandbox|-Xcc x|--sdk x",
    ),
    (
        "go test|go build|go list|go vet",
        "-run -bench -f --run --bench",
        "-exec=./x|--exec ./x|-toolexec=./x|--ldflags=x|-gcflags=x|--vettool=./x|-overlay=x",
    ),
    (
        "cargo build|cargo test|cargo nextest run",
        "-E",
        "--config=x|--config x=y|-Zx",
    ),
    (
        "sort",
        "-k -t -T -S",
        "--compress-program=./x|--co ./x|--files0-from=a|-o /x",
    ),
    (
        "rg a",
        "-e --regexp -g --glob -r --replace -t --type --color -m -A -E",
        "--pre=./x|--pre ./x|--hostname-bin=./x",
    ),
    ("sed p", "-e -E -n", "-e '1e ls'|--expression='1e ls'|-f x"),
    (
        "actionlint",
        "-format -ignore --format --ignore",
        "-shellcheck=./x|--shellcheck=./x|-shellcheck ./x|--shellcheck ./x|-pyflakes=./x|--pyflakes=./x|-pyflakes ./x|--pyflakes ./x",
    ),
    (
        "cd src && make|cd src && tar cf a.tar|cd src && npm|cd src && pnpm|cd src && go build",
        "-C",
        "-C .. -C .. test|-C .. -C .. -C .. test",
    ),
    ("cd src && git", "-C", "-C .. -C .. -C .. status"),
    ("find .", "-newer", "-delete|-exec rm {} +|-fprint /tmp/x"),
    ("timeout", "-s -k", "--x 5 ls|5 rm a"),
];

fn behind(line: &str, text: &str, never: &str) -> Vec<String> {
    let mut betweens = vec!["", " a", "=a", "="];
    if !HAND_ON.iter().any(|h| line.starts_with(h)) {
        betweens.extend([" --", " a --"]);
    }
    let one = |between: &&str| format!("{line} {text}{between} {never}");
    let lines = betweens.iter().map(one);
    lines.flat_map(|l| [format!("{l} a"), l]).collect()
}

#[test]
fn an_option_that_takes_a_value_hides_no_forbidden_one_behind_it() {
    let mut lines = Vec::new();
    for (verbs, texts, never) in VERBS {
        for line in verbs.split('|') {
            for never in never.split('|') {
                lines.push(format!("{line} {never}"));
                for text in texts.split(' ') {
                    lines.extend(behind(line, text, never));
                }
            }
        }
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}
