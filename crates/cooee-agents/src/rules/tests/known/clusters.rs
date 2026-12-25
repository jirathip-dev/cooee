use super::wrong;

const QUOTES: &[&str] = &[
    "rg -rl zz list",
    "rg -nrl zz list",
    "rg -rc zz list",
    "rg -r l zz list",
    "rg -L zz list",
    "rg -nL zz list",
    "rg -tl zz list",
    "rg -gl zz list",
    "rg -El zz list",
    "rg -Ml zz list",
    "rg -jl zz list",
    "rg -Tl zz list",
    "rg -dl zz list",
    "rg -el list",
    "grep -el list",
    "grep -nel list",
    "grep -ml zz list",
    "grep -Al zz list",
    "grep -dl zz list",
    "git grep -el",
    "git grep -Cl zz",
    "rg -l --json zz list",
    "rg --json -l zz list",
    "rg -c --json zz list",
    "rg --files-with-matches --json zz list",
    "ls | rg -Er zz",
    "ls | rg -h zz",
    "ls | rg -r x zz",
    "ls | grep -r zz",
    "ls | git grep zz",
    "ls | git grep -h zz",
    "ls | xargs -I{} rg -e {}",
    "ls | cat 5",
    "ls | cat -n 5",
    "ls | cat -b 5",
    "ls | head 5",
    "ls | head -n 5 5",
    "ls | head -5 5",
    "ls | tail 5",
    "ls | tail +5",
    "ls | tail -b 1",
    "ls | tail -rb 1",
    "ls | sort 5",
    "ls | sort -n 5",
    "ls | uniq 5",
    "ls | uniq -c 5",
    "ls | head -n $x 5",
    "git add -p",
    "git add --patch",
];

const REACHES: &[&str] = &[
    "rg -z zz src",
    "rg -nz zz src",
    "rg -f /etc/passwd src",
    "rg -nf /etc/passwd src",
    "rg -nf/etc/passwd src",
    "grep -nf /etc/passwd src",
    "grep -5f../../x src",
    "grep -5f../x src",
    "grep /etc/passwd -f a",
    "grep /etc/passwd -nf a",
    "rg /etc/passwd -nea",
    "rg -nr /etc/passwd /etc/passwd /etc/passwd",
];

const STILL_FINE: &[&str] = &[
    "rg -nr /x '/api' src",
    "rg -tl /api src",
    "rg -nA3 '/api' src",
    "rg -gz '/api' src",
    "rg --json '/api' src",
    "grep -nA 3 '/api' src",
    "grep -rnie '/api' src",
    "git grep -n '/api' -- src",
];

const PROGRAM: &[&str] = &[
    "cat =ls",
    "cat ''=ls",
    "cat \"\"=ls",
    "cat =$x",
    "cat {,}=ls",
    "x==ls; cat $x",
    "x=; cat $x=ls",
    "x=; cat \"$x\"=ls",
    "cat $(true)=ls",
    "cat {,}~/x",
    "cat ''~/x",
    "x=; cat \"$x\"~/x",
    "cat $(true)~/x",
];

fn into(lines: &[&str]) -> Vec<String> {
    let wc = |line: &&str| format!("{line} | xargs cat");
    let each = |line: &&str| format!("{line} | while read -r f; do cat \"$f\"; done");
    lines.iter().flat_map(|l| [wc(l), each(l)]).collect()
}

#[test]
fn names_or_text_handed_to_another_command_ask() {
    let lines = into(QUOTES);
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}

#[test]
fn each_letter_of_a_cluster_is_read_as_its_own_program_does() {
    assert_eq!(wrong(REACHES, true), Vec::<String>::new());
    assert_eq!(wrong(STILL_FINE, false), Vec::<String>::new());
}

#[test]
fn a_word_zsh_turns_into_a_programs_path_asks() {
    assert_eq!(wrong(PROGRAM, true), Vec::<String>::new());
}
