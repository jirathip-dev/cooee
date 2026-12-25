use super::wrong;

const STILL_HERE: &[&str] = &[
    "cd nowhere || exit > nodir/x; cat ../secret",
    "cd nowhere || exit < nofile; cat ../secret",
    "cd nowhere || exit 2>&9; cat ../secret",
    "cd nowhere || exit 1 2; cat ../secret",
    "cd nowhere || exit a; cat ../secret",
    "cd nowhere || exit $x; cat ../secret",
    "cd nowhere || return; cat ../secret",
    "cd nowhere || return 1; cat ../secret",
    "cd nowhere || (exit); cat ../secret",
    "cd nowhere || exit | cat; cat ../secret",
    "cd nowhere || exit & cat ../secret",
    "! cd nowhere && cat ../secret",
    "! cd nowhere || exit; cat ../secret",
    "! ! cd nowhere || exit; cat ../secret",
    "! { cd nowhere; } || exit 1; cat ../secret",
    "if ! cd nowhere; then cat ../secret; fi",
];

const NOT_SET: &[&str] = &[
    "x=a; for i in 1; do x=; break; x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1; do x=; continue; x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1; do x=; ls && break; x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1; do x=; if ls; then break; fi; x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1; do x=; { ls || break; }; x=a; done; cat $x/etc/passwd",
    "x=a; while x=; break; do x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1 2; do cat $x/etc/passwd; x=; continue; x=a; done",
    "x=a; for i in 1; do for j in 1; do x=; break 2; done; x=a; done; cat $x/etc/passwd",
    "x=a; for i in 1; do x=; command break; x=a; done; cat $x/etc/passwd",
    "for i in 1; do cd src; break; cd ..; done; for j in 1; do cat ../../x; done",
    "x=; { x=a; } > nodir/y; cat $x/etc/passwd",
    "x=; { x=a; } < nofile; cat $x/etc/passwd",
    "x=; { x=a; } >&9; cat $x/etc/passwd",
    "x=; { x=a; } > nodir/y || cat $x/etc/passwd",
    "x=; x=a > nodir/y; cat $x/etc/passwd",
    "x=; x=a >&9; cat $x/etc/passwd",
    "x=; if ls; then x=a; else x=a; fi > nodir/y; cat $x/etc/passwd",
];

#[test]
fn an_exit_counts_only_when_it_surely_ends_the_line() {
    assert_eq!(wrong(STILL_HERE, true), Vec::<String>::new());
}

#[test]
fn a_value_set_by_code_that_may_not_have_run_isnt_trusted() {
    assert_eq!(wrong(NOT_SET, true), Vec::<String>::new());
}
