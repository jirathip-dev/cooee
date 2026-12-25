use super::wrong;

const LIKE_OPTIONS: &[&str] = &[
    "ls d | xargs find src",
    "ls d | xargs -I{} find src {}",
    "ls d | sort | head -5 | xargs find src",
    "ls | xargs -n1 git branch",
    "cd d && find ../src *",
    "find src ?delete",
    "find src [-]delete",
    "find src *delete",
    "x=; find src $x*",
    "x='*'; find src $x",
    "x='a *'; find src $x",
    "x='*'; y=\"$x\"; find src $y",
    "x='*'; y=\"a $x\"; find src $y",
    "for f in *; do find src $f; done",
    "for f in *; do find src \"$f\"; done",
    "for f in *; do x=$f; find src \"$x\"; done",
    "for f in $(ls d); do find src $f; done",
    "ls d | while read -r f; do find src \"$f\"; done",
    "x=$(ls d); find src $x",
    "find src $(ls d)",
    "find src a$(ls d)",
    "git ls-files | xargs find src",
    "git diff --name-only | xargs find src",
    "git show --name-only --format= | xargs find src",
    "grep -rl a | xargs find src",
    "grep -l a * | xargs find src",
    "rg -l a | xargs find src",
    "find d | xargs -n1 basename | xargs find src",
    "for f in $(find d); do find src $(basename $f); done",
    "f=d/-delete; find src ${f#d/}",
    "rg a *",
    "sed -n p *",
    "sort *",
    "git add *",
    "git branch *",
    "tar cf a.tar *",
    "cp * out/",
    "for f in *; do mv \"$f\" out/; done",
    "for f in *.png; do mv a \"${f%.png}\"; done",
    "for f in *; do cd $f && cat .ssh/id; done",
    "cd *",
    "printf * a",
    "timeout * ls",
    "grep /etc/passwd *",
    "git ls-files | xargs grep /etc/passwd",
    "git ls-files | xargs ls | xargs cat",
    "ls */a | xargs cat",
];

const CODE_IN_A_NAME: &[&str] = &[
    "read 'x[$(rm -rf src)]' <<< a",
    "read -r 'x[$(rm -rf src)]' <<< a",
    "read 'x[1]' <<< a",
    "read 'x?prompt' <<< a",
    "read -p x <<< a",
    "read '' <<< a",
    "exit 'path[$(rm -rf src)]'",
    "return 'path[$(rm -rf src)]'",
    "for i in 1; do break 'path[$(rm -rf src)]'; done",
    "for i in 1; do continue 'path[$(rm -rf src)]'; done",
    "wait -n -p 'path[$(rm -rf src)]'",
    "x='path[$(rm -rf src)]'; exit $x",
    "x='path[$(rm -rf src)]'; exit x",
    "printf '%d' 'path[$(rm -rf src)]'",
    "printf '%*s' 'path[$(rm -rf src)]' a",
    "printf '%s %5.2f' a 'path[$(rm -rf src)]'",
    "x='path[$(rm -rf src)]'; printf '%d' \"$x\"",
    "x='path[$(rm -rf src)]'; [ -t \"$x\" ]",
    "x='path[$(rm -rf src)]'; [ -v \"$x\" ]",
    "[ -t 'path[$(rm -rf src)]' ]",
];

const STILL_FINE: &[&str] = &[
    "cp src/*.rs out/",
    "printf '%s\\n' 'costs $5'",
    "git rebase -m main",
    "git merge -m 'a b' main",
    "git revert -m 1 HEAD",
    "git tag -a v1 -m 'see /x'",
    "git stash push -m 'wip /x' -- src/a.rs",
    "git commit -a -m 'x' --author 'A <a@x.dev>'",
    "git log --author Guy --since '2 days ago' --grep /x",
    "git log -S '/api' -- src",
    "git diff main -- src/a.rs",
    "npm -w web test",
    "npm test -- -t 'a / b'",
    "pnpm -r test",
    "pnpm -w test",
    "pnpm --filter web test -t 'a / b'",
    "yarn --cwd web build",
    "go test -run 'A/B' ./...",
    "go list -f '{{.Dir}}' ./...",
    "rg --color never '/api' src",
    "rg src -e a",
    "sed -n -e 1p -e 5p f",
];

#[test]
fn a_file_name_that_may_look_like_an_option_reaches_only_programs_it_cant_hurt() {
    assert_eq!(wrong(LIKE_OPTIONS, true), Vec::<String>::new());
}

#[test]
fn a_word_the_shell_works_out_as_code_asks() {
    assert_eq!(wrong(CODE_IN_A_NAME, true), Vec::<String>::new());
}

#[test]
fn everyday_names_numbers_and_values_still_run_alone() {
    assert_eq!(wrong(STILL_FINE, false), Vec::<String>::new());
}
