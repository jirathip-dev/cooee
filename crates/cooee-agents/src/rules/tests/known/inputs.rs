use super::wrong;

const PATCH: &str = "--- a/u\n+++ b/u\n@@ -1 +1 @@\n-a\n+b";

const BEGIN: &str = "*** Begin Patch\n*** Update File: u\n@@\n-a\n+b\n*** End Patch";

const SOLE: &[&str] = &[
    " <<'A'",
    " 0<<'A'",
    " <<'A' 2>/dev/null",
    " <<'A' > out.txt",
];

const MORE: &[&str] = &[
    " <<'A' < x",
    " < x <<'A'",
    " <<'A' 0< x",
    " <<'A' <&3",
    " <&3 <<'A'",
    " <<'A' 0<&3",
    " <<'A' 0>&3",
    " <<'A' <<< x",
    " <<'A' < /dev/null",
    " 1<<'A'",
    " 3<<'A'",
    " 10<<'A'",
];

const FEEDS: &[&str] = &[
    "< x",
    "0< x",
    "<&3",
    "0<&3",
    "0>&3",
    "3<&0 <&4",
    "<<< x",
    "< /dev/stdout",
    "< /dev/null",
    "<<'A'\nx\nA",
    "0<<'A'\nx\nA",
    "<<'A' <<'B'\nx\nA\nx\nB",
];

const MIXED: &[&str] = &[
    "[ 1 -eq /etc/passwd ] 2>&1 | xargs cat",
    "[ 1 -eq /etc/passwd ] 2>/dev/stdout | xargs cat",
    "[ 1 -eq /etc/passwd ] &>/dev/stdout | xargs cat",
    "[ 1 -eq /etc/passwd ] 1>&2 2>&1 | xargs cat",
    "{ [ 1 -eq /etc/passwd ]; } 2>&1 | xargs cat",
    "{ [ 1 -eq /etc/passwd ] 2>&3; } 3>&1 | xargs cat",
    "if [ 1 -eq /etc/passwd ]; then ls; fi 2>&1 | xargs cat",
    "for f in $([ 1 -eq /etc/passwd ] 2>&1); do cat $f; done",
    "ls 2>&$x | xargs cat",
    "ls | { rg zz & wait; } | xargs cat",
];

fn given(command: &str, redirects: &[&str], text: &str) -> Vec<String> {
    let line = |r: &&str| format!("{command}{r}\n{text}\nA");
    redirects.iter().map(line).collect()
}

fn asking(lines: &[String]) -> Vec<String> {
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    wrong(&lines, true)
}

#[test]
fn a_patch_in_the_line_asks_whatever_feeds_it() {
    for (command, text) in [
        ("git apply", PATCH),
        ("git apply -", PATCH),
        ("apply_patch", BEGIN),
    ] {
        let piped = format!("cat x | {command}");
        let twice = format!("{command} <<'A' <<'B'\n{text}\nA\n{text}\nB");
        let asks = [
            given(command, MORE, text),
            given(command, SOLE, text),
            given(&piped, SOLE, text),
            vec![twice, format!("{command} < x"), format!("{command} <&3")],
        ];
        assert_eq!(asking(&asks.concat()), Vec::<String>::new());
    }
}

#[test]
fn names_from_a_pipe_ask_whatever_else_feeds_the_command() {
    let xargs = |feed: &&str| format!("{{ ls | xargs cat {feed}\n}} 3< list 4< list");
    let read = |feed: &&str| format!("ls | {{ read x {feed}\ncat \"$x\"; }} 3< list 4< list");
    let direct = |feed: &&str| format!("ls | while read -r x; do cat $x; done {feed}");
    let lines = FEEDS.iter().flat_map(|f| [xargs(f), read(f), direct(f)]);
    let lines: Vec<String> = lines.collect();
    assert_eq!(asking(&lines), Vec::<String>::new());
}

#[test]
fn an_error_message_mixed_into_the_output_isnt_a_list_of_names() {
    assert_eq!(wrong(MIXED, true), Vec::<String>::new());
}
