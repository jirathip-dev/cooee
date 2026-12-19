//! Cooee CLI entry point (`setup`, `serve`, `pair`, `perf`).

fn main() {
    let status = cooee_server::health();
    assert!(status.ok);
}
