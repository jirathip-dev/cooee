use super::{
    line::Word,
    options::{
        Folders, Read,
        Takes::{Files, Nothing},
        exact, find, letters,
    },
    search::git_grep,
};

const BARE: &str = "\
count-objects: -H -v
remote: -v --verbose";

const VERBS: &str = "\
add: -A -f -n -N -u -v --all --dry-run --force --intent-to-add --update --verbose
apply: -p -q -R -v --cached --check --numstat --quiet --recount --reverse --stat --summary --verbose
blame: -b -C -e -f -l -M -n -p -s -t -w --porcelain --show-name | -L
branch: -a -l -q -r -t -v --all --color --column --contains --list --merged --no-color --no-contains \
    --no-merged --no-track --points-at --quiet --remotes --show-current --sort --track --verbose | -u \
    --set-upstream-to
cat-file: -e -p -s -t
check-ignore: -n -q -v --no-index
checkout: -q -t --detach --no-track --quiet --track | -b
cherry-pick: -n -x --allow-empty --continue --ff --no-commit --no-edit --quit | -m --mainline
commit: -a -i -o -q -s -v --all --allow-empty --allow-empty-message --amend --dry-run --include --no-edit \
    --only --quiet --reset-author --signoff --verbose | -C -F --author --date --file --fixup --reuse-message \
    --squash | -m --message --trailer
config: -l --get --get-all --global --list --local --show-origin --show-scope --system
describe: --abbrev --all --always --contains --dirty --exact-match --first-parent --long --tags | --exclude \
    --match
diff diff-index diff-tree: -b -B -C -D -M -p -r -R -s -u -w -z --abbrev --cached --check --color \
    --color-words --compact-summary --cumulative --diff-filter --dirstat --exit-code --find-renames \
    --full-index --function-context --ignore-all-space --ignore-blank-lines --ignore-space-change \
    --merge-base --minimal --name-only --name-status --no-color --no-commit-id --no-patch --no-prefix \
    --no-renames --numstat --patch --patch-with-stat --pickaxe-all --pickaxe-regex --quiet --raw --relative \
    --root --shortstat --staged --stat --submodule --summary --text --unified --word-diff | -U | -G -S
for-each-ref: --contains --count --merged --no-merged --points-at --sort | | --format=
init: -q --quiet | -b --initial-branch
log reflog rev-list show whatchanged: -b -B -C -c -D -E -F -g -i -m -M -p -P -s -u -w -z -# --abbrev \
    --abbrev-commit --all --all-match --author-date-order --boundary --branches --cc --cherry-mark \
    --cherry-pick --children --color --compact-summary --count --date-order --decorate --diff-filter \
    --find-renames --first-parent --follow --full-diff --full-history --graph --ignore-all-space \
    --ignore-space-change --invert-grep --left-right --max-count --merges --name-only --name-status \
    --no-color --no-decorate --no-merges --no-patch --no-renames --no-walk --numstat --objects --oneline \
    --parents --patch --pickaxe-all --pickaxe-regex --quiet --raw --regexp-ignore-case --relative --remotes \
    --reverse --shortstat --simplify-by-decoration --skip --stat --summary --tags --text --topo-order \
    --unified --walk-reflogs --word-diff | -L -n -U | -G -S --after --author --before --committer --date= \
    --format= --grep --pretty= --since --until
ls-files: -c -d -m -o -s -t -u -z --cached --deleted --directory --error-unmatch --exclude-standard \
    --full-name --modified --others --stage --unmerged | -x --exclude
ls-tree: -d -l -r -t -z --full-name --full-tree --long --name-only --name-status
merge-base: -a --all --fork-point --is-ancestor --octopus
merge: -n -q --continue --ff --ff-only --no-commit --no-edit --no-ff --no-stat --quiet --quit --squash \
    --stat | | -m --message
mv: -k -n -v
name-rev: --always --name-only --tags
rebase: -m -q -r --autostash --continue --fork-point --keep-base --merge --no-autostash --no-fork-point \
    --quiet --quit --rebase-merges --update-refs | --onto
reset: -q --mixed --quiet --soft
restore: -q -S --quiet --staged | -s --source
rev-parse: -q --abbrev-ref --absolute-git-dir --all --branches --git-common-dir --git-dir --git-path \
    --is-inside-work-tree --is-shallow-repository --path-format --quiet --short --show-cdup --show-prefix \
    --show-toplevel --symbolic-full-name --verify
revert: -n --continue --no-commit --no-edit --quit | -m --mainline
shortlog: -c -e -n -s --all --no-merges
show-ref: -d -q -s --hash --head --heads --tags --verify
stash: -a -k -p -q -S -u --all --include-untracked --index --keep-index --name-only --no-keep-index --patch \
    --quiet --staged --stat | | -m --message
status: -b -s -u -uall -uno -unormal -v -z --branch --ignored --long --porcelain --short --untracked-files
switch: -d -q -t --detach --guess --no-guess --no-track --quiet --track | -c --create
tag: -a -l -n --annotate --contains --list --merged --points-at --sort | -F --file | -m --message";

pub(super) fn runs(here: &Folders<'_>, args: &[Word]) -> bool {
    let read = here.lead(args, exact("--no-optional-locks --no-pager -P | | | -C"));
    read.is_some_and(|read| match read.words {
        [verb, args @ ..] => !verb.glob && does(&read.here, &verb.text, args),
        [] => false,
    })
}

fn does(here: &Folders<'_>, verb: &str, args: &[Word]) -> bool {
    let (first, rest) = args
        .split_first()
        .map_or(("", args), |(first, rest)| (first.text.as_str(), rest));
    let named = match (verb, first) {
        ("grep", _) => return git_grep(here, args),
        ("remote", "get-url") => return here.allows(rest, &Files, letters("--all --push")),
        ("worktree", "list") => {
            return here.allows(rest, &Nothing, letters("-v -z --porcelain"));
        }
        ("stash", "push" | "pop" | "apply" | "list" | "show")
        | ("config", "get" | "list")
        | ("reflog", "show") => true,
        _ => false,
    };
    let args = if named { rest } else { args };
    let (takes, table) = match verb {
        "count-objects" | "remote" => (Nothing, BARE),
        _ => (Files, VERBS),
    };
    let read = find(table, verb).and_then(|row| here.read(args, letters(row)));
    let from_top = args.iter().any(|w| w.text.starts_with(':'));
    read.is_some_and(|read| !from_top && takes.fit(&read) && keeps(verb, &read, named))
}

fn keeps(verb: &str, read: &Read<'_>, named: bool) -> bool {
    match verb {
        "apply" => read.has("--cached --check --numstat --stat --summary"),
        "checkout" => read.has("-b --detach") && read.plain.len() < 2,
        "config" => named || read.has("-l --get --get-all --list"),
        "restore" => read.has("-S --staged"),
        "reflog" | "stash" => named || read.plain.is_empty(),
        _ => true,
    }
}
