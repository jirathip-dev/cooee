use std::fs;

use crate::hub::tests::{hub, scratch, seed};

/// An empty or short `mcp.key` is remade on open, so a thread's token isn't `sha256(":<thread>")`.
#[test]
fn a_weak_mcp_key_is_remade() {
    for weak in ["", "short\n"] {
        let dir = scratch(&format!("weak-key-{}", weak.len()));
        fs::create_dir_all(dir.join("data")).unwrap();
        fs::write(dir.join("data/mcp.key"), weak).unwrap();
        seed(&dir, "t1", "");
        let hub = hub(&dir);
        let guess = cooee_core::mcp::token(weak.trim(), "t1");
        assert!(
            hub.token_of("t1", &guess).is_err(),
            "{weak:?} key token accepted"
        );
        let key = fs::read_to_string(dir.join("data/mcp.key")).unwrap();
        assert!(key.trim().len() >= 64);
        let real = cooee_core::mcp::token(key.trim(), "t1");
        assert!(hub.token_of("t1", &real).is_ok());
        fs::remove_dir_all(&dir).ok();
    }
}
