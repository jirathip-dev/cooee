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

#[test]
fn a_routine_save_keeps_the_comments() {
    let dir = std::env::temp_dir().join(format!("cooee-disk-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    let mine = "# mine\n\n[[routine]]\nid = \"r1\" # first\nname = \"Renewals\"\n\
                when = \"0 9 * * 1\"\nprompt = \"Renewals due?\"\nplace = { in = \"chat\", thread = \"t-1\" }\n";
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("routines.toml"), mine).unwrap();
    let file = cooee_core::routines::Routines::new(&dir, &dir);
    let mut r = file.load().unwrap();
    r.routines[0].prompt = "Renewals?".to_owned();
    file.save(&r).unwrap();
    let now = std::fs::read_to_string(dir.join("routines.toml")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(now, mine.replace("Renewals due?", "Renewals?"));
}

const TWO: &str = "[[mcp]]\nserver = \"gh\"\n[[mcp]]\nserver = \"gl\"\ntools = []\n";

#[test]
fn a_row_taken_out_leaves_the_other_rows_their_own_keys() {
    let gh = "[[mcp]]\nserver = \"gh\"\n";
    let gl = "[[mcp]]\nserver = \"gl\"\ntools = []\n";
    let text = "[[mcp]]\nserver = \"gh\"\n\n# work\n[[mcp]]\nserver = \"gl\"\ntool = [\"read\"]\n";
    let left = "\n# work\n[[mcp]]\nserver = \"gl\"\ntool = [\"read\"]\n";
    assert_eq!(patch(text, TWO, gl).unwrap(), left);
    assert_eq!(patch(text, TWO, gh).unwrap(), gh);
    let inline = "mcp = [{ server = \"gh\" }, { server = \"gl\", tool = [\"read\"] }]\n";
    assert_eq!(
        patch(inline, TWO, gl).unwrap(),
        "mcp = [{ server = \"gl\", tool = [\"read\"] }]\n"
    );
}

#[test]
fn rows_that_move_or_join_keep_their_own_keys() {
    let text = "a = 1\n\n[[mcp]]\nserver = \"gh\"\nfuse = 1\n\n[[mcp]]\nserver = \"gl\"\nfuse = 2\n\n[mail]\non = true\n";
    let mail = "[mail]\non = true\n";
    let was = format!("a = 1\n[[mcp]]\nserver = \"gh\"\n[[mcp]]\nserver = \"gl\"\n{mail}");
    let now = format!(
        "a = 1\n[[mcp]]\nserver = \"gl\"\ntools = [\"x\"]\n[[mcp]]\nserver = \"new\"\n[[mcp]]\nserver = \"gh\"\n{mail}"
    );
    let out: toml::Table = toml::from_str(&patch(text, &was, &now).unwrap()).unwrap();
    let want = "a = 1\n[[mcp]]\nserver = \"gl\"\nfuse = 2\ntools = [\"x\"]\n[[mcp]]\nserver = \"new\"\n\
                [[mcp]]\nserver = \"gh\"\nfuse = 1\n[mail]\non = true\n";
    assert_eq!(out, toml::from_str(want).unwrap());
}

#[test]
fn two_rows_of_one_server_are_told_apart_by_account() {
    let row = |account: &str, more: &str| {
        format!("[[mcp]]\nserver = \"gh\"\naccount = \"{account}\"\n{more}")
    };
    let text = row("a", "fuse = 1\n") + &row("b", "fuse = 2\n");
    let was = row("a", "") + &row("b", "");
    let tools = "tools = [\"x\"]\n";
    let out = patch(&text, &was, &row("b", tools)).unwrap();
    assert_eq!(out, row("b", &format!("fuse = 2\n{tools}")));
}

#[test]
fn a_row_on_another_account_never_takes_a_row_s_unknown_keys_by_guess() {
    let both = |rows: &[(&str, &str)]| {
        let table = |(account, more): &(&str, &str)| {
            let more = more.replace(", ", "\n");
            format!("[[mcp]]\nserver = \"gh\"\naccount = \"{account}\"{more}\n")
        };
        let inline = |(account, more): &(&str, &str)| {
            format!("{{ server = \"gh\", account = \"{account}\"{more} }}")
        };
        let inline: Vec<String> = rows.iter().map(inline).collect();
        let tables: String = rows.iter().map(table).collect();
        [tables, format!("mcp = [{}]\n", inline.join(", "))]
    };
    let (a, b) = (("a", ", fuse = 1"), ("b", ", fuse = 2"));
    let (c, d) = (("c", ""), ("d", ""));
    for (text, now, want) in [
        (vec![a, b], vec![c], vec![c]),
        (vec![a, b], vec![c, d], vec![c, d]),
        (vec![a, b], vec![("b", ""), c], vec![b, c]),
        (vec![a], vec![c, d], vec![c, d]),
        (vec![a], vec![c], vec![("c", ", fuse = 1")]),
    ] {
        let bare: Vec<_> = text.iter().map(|(account, _)| (*account, "")).collect();
        let [was, now] = [&bare, &now].map(|rows| both(rows)[0].clone());
        for (text, want) in both(&text).iter().zip(both(&want)) {
            let out: toml::Table = toml::from_str(&patch(text, &was, &now).unwrap()).unwrap();
            assert_eq!(out, toml::from_str(&want).unwrap(), "{text} to {now}");
        }
    }
}

#[test]
fn an_inline_table_changes_only_the_keys_that_differ() {
    let was = "[heartbeat]\non = false\nmodel = \"x\"\n";
    let now = "[heartbeat]\non = true\nper_day = 3\n";
    let text = "heartbeat = { on = false, model = \"x\", fuse = 3 } # mine\n";
    assert_eq!(
        patch(text, was, now).unwrap(),
        "heartbeat = { on = true, fuse = 3, per_day = 3 } # mine\n"
    );
    let nested = "[a]\nb = { c = { on = false, fuse = 1 }, fuse = 2 }\n";
    let (was, now) = ("[a.b.c]\non = false\n", "[a.b.c]\non = true\n");
    assert_eq!(
        patch(nested, was, now).unwrap(),
        nested.replace("false", "true")
    );
}

#[test]
fn rows_written_two_ways_keep_their_own_keys() {
    let row = |server: &str, more: &str| format!("[[mcp]]\nserver = \"{server}\"\n{more}");
    let was = row("gh", "tools = []\n") + &row("abc", "");
    let text = "mcp = [{ server = 'gh', tool = ['read'] }, ['abc']] # mine\n";
    assert_eq!(
        patch(text, &was, &row("gh", "tools = []\n")).unwrap(),
        "mcp = [{ server = 'gh', tool = ['read'] }] # mine\n"
    );
    assert_eq!(
        patch(text, &was, &row("abc", "")).unwrap(),
        "mcp = [['abc']] # mine\n"
    );
    let more = was.clone() + &row("new", "");
    assert_eq!(
        patch(text, &was, &more).unwrap(),
        text.replace("]] #", "], { server = \"new\" }] #")
    );
    let named = row("gh", "tools = []\n") + &row("abc", "account = \"a\"\n");
    assert_eq!(
        patch(text, &was, &named).unwrap(),
        text.replace("['abc']", "{ server = \"abc\", account = \"a\" }")
    );
}

#[test]
fn an_edit_that_would_drop_a_value_no_key_names_is_refused() {
    let was = "[[mcp]]\nserver = \"gh\"\ntools = []\n";
    let row = "mcp = [['gh', [], 'main', { fuse = 1 }]]\n";
    let now = was.replace("[]", "[\"read\"]");
    assert!(patch(row, was, &now).is_err());
    assert_eq!(patch(row, was, was).unwrap(), row);
    let was = "[purpose]\nrole = \"r\"\nuse = \"u\"\n";
    let now = was.replace("\"r\"", "\"new\"");
    assert!(patch("purpose = ['r', 'u', 3]\n", was, &now).is_err());
    let out: toml::Table =
        toml::from_str(&patch("purpose = ['r', 'u']\n", was, &now).unwrap()).unwrap();
    assert_eq!(out, toml::from_str(&now).unwrap());
}

#[test]
fn a_value_too_many_that_repeats_a_known_one_is_not_dropped() {
    let pick = "[[mcp]]\nserver = \"gh\"\ntools = []\naccount = \"main\"\n";
    let more = pick.replace("[]", "[\"read\"]");
    for extra in ["'gh'", "[]", "'main'"] {
        let row = format!("mcp = [['gh', [], 'main', {extra}]]\n");
        assert!(patch(&row, pick, &more).is_err(), "{extra}");
        assert_eq!(patch(&row, pick, pick).unwrap(), row);
    }
    let whole = "mcp = [['gh', [], 'main']]\n";
    let out: toml::Table = toml::from_str(&patch(whole, pick, &more).unwrap()).unwrap();
    assert_eq!(out, toml::from_str(&more).unwrap());
    let (was, now) = (
        "[purpose]\nrole = \"r\"\nuse = \"r\"\n",
        "[purpose]\nrole = \"r\"\nuse = \"new\"\n",
    );
    assert!(patch("purpose = ['r', 'r', 'r']\n", was, now).is_err());
    let out: toml::Table =
        toml::from_str(&patch("purpose = ['r', 'r']\n", was, now).unwrap()).unwrap();
    assert_eq!(out, toml::from_str(now).unwrap());
}
