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
    let mut want = table(table(&root, "workspace"), "lints").clone();
    want.get_mut("rust")
        .and_then(toml::Value::as_table_mut)
        .unwrap()
        .insert("unsafe_code".into(), "deny".into());
    for ours in [
        concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"),
        concat!(env!("CARGO_MANIFEST_DIR"), "/../cooee-viewer/Cargo.toml"),
    ] {
        assert_eq!(table(&manifest(ours), "lints"), &want, "{ours}");
    }
}
