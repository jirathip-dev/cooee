use super::wrong;

const CUT_FOLDER: &[&str] = &[
    "cat @/secret",
    "cat \"@/secret\"",
    "ls @",
    "ls > @/x",
    "ls > \"@/x\"",
    "cd @ && cat secret",
    "cd \"@\" && cat secret",
    "x=@; cat $x/secret",
    "x=\"@\"; cat \"$x/secret\"",
    "for d in @; do cat $d/secret; done",
];

const BARE_BRACE: &[&str] = &[
    "{ echo } always { ./frob a; }",
    "{ echo } always { rm -r src; }",
    "{ echo } always { git push; }",
    "if ls; then { echo } always { ./frob a; }; fi",
    "for i in 1; do { echo } always { ./frob a; }; done",
    "{ { echo } always { ./frob a; }; }",
    "echo }",
    "echo } always { ls",
    "if ls; then echo }; fi",
    "for i in 1; do echo }; done",
    "{ echo }; }",
];

#[test]
fn a_folder_cut_from_the_one_a_line_runs_in_asks() {
    let cuts = ["${PWD%/w}", "${PWD%%/w}"];
    let lines = CUT_FOLDER.iter();
    let lines = lines.flat_map(|line| cuts.map(|cut| line.replace('@', cut)));
    let lines: Vec<String> = lines.collect();
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    assert_eq!(wrong(&lines, true), Vec::<String>::new());
}

#[test]
fn a_bare_brace_asks_and_a_quoted_one_is_text() {
    assert_eq!(wrong(BARE_BRACE, true), Vec::<String>::new());
    let quoted = ["echo '}'", "grep -n '}' src/a.rs", "echo '} always { ls'"];
    assert_eq!(wrong(&quoted, false), Vec::<String>::new());
}
