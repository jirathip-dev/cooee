//! Cargo can't inherit the workspace's `[lints]` and override one, so this crate copies them: this keeps the copy
//! equal to the workspace's, but for `unsafe_code`, which is `deny` here (not `forbid`) for the audited FFI.
#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use toml::Table;

fn manifest(path: &str) -> Table {
    std::fs::read_to_string(path).unwrap().parse().unwrap()
}

fn table<'a>(t: &'a Table, key: &str) -> &'a Table {
    t.get(key).and_then(toml::Value::as_table).unwrap()
}

#[test]
fn the_lints_are_the_workspaces_but_unsafe_code() {
    let root = manifest(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"));
    let ours = manifest(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let mut want = table(table(&root, "workspace"), "lints").clone();
    let mut got = table(&ours, "lints").clone();
    for lints in [&mut want, &mut got] {
        let rust = lints
            .get_mut("rust")
            .and_then(toml::Value::as_table_mut)
            .unwrap();
        assert!(rust.remove("unsafe_code").is_some());
    }
    assert_eq!(got, want);
    let rust = table(table(&ours, "lints"), "rust");
    assert_eq!(rust["unsafe_code"].as_str(), Some("deny"));
}
