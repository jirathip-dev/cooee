use cooee_core::disk::patch;

#[test]
fn a_patch_changes_only_the_keys_that_differ() {
    let text = "# mine\nname = 'A' # kept\n\nmodel = \"x\" # why\n\n[env]\n# a var\nA = \"1\"\n\n\
                    [[r]]\nid = \"1\"\n# note\nn = 1\n\n[[r]]\nid = \"2\"\nn = 2\n";
    let was = "name = \"A\"\nmodel = \"x\"\n[env]\nA = \"1\"\n[[r]]\nid = \"1\"\nn = 1\n[[r]]\nid = \"2\"\nn = 2\n";
    let now = "name = \"A\"\nmodel = \"y\"\npinned = true\n[env]\nA = \"1\"\nB = \"2\"\n[[r]]\nid = \"1\"\nn = 3\n";
    let out = patch(text, was, now).unwrap();
    assert_eq!(
        out,
        "# mine\nname = 'A' # kept\n\nmodel = \"y\" # why\npinned = true\n\n[env]\n# a var\nA = \"1\"\nB = \"2\"\n\n\
             [[r]]\nid = \"1\"\n# note\nn = 3\n"
    );
    assert_eq!(patch(&out, now, now).unwrap(), out);
}

// #3 (Wave 3) ports `a_routine_save_keeps_the_comments` with the routine book (`routines.toml`).
