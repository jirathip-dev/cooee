use std::fs;

use super::Home;

/// The consolidation routine's mark on its runs (#219), and its watermark's key with the persona's id after a `-`.
pub const CONSOLIDATE: &str = "consolidate";

/// What a consolidation run is told (#219).
pub const CONSOLIDATION: &str = "This is your consolidation run. Call history once with no arguments: it gives what \
was said since the last run. Write a short factual summary with remember scope log. Then propose changes to your notes with remember, preferring to replace or merge a note \
over adding one, and a skill with skill propose only for something done at least twice. Each is a card the owner \
approves; nothing is saved before. Stop after this one pass.";

/// The heartbeat's mark on its runs (#498), and its watermark's key with the persona's id after a `-`.
pub const HEARTBEAT: &str = "heartbeat";

/// What a heartbeat run is told (#498), its notify rule and what is new after it.
pub const BEAT: &str = "This is your heartbeat run. Below is what is new in your threads and your routines' results \
since the last run; look at your attached connectors too where they bear on it. Decide in this one pass and act on \
nothing: anything you would do waits on a card the owner answers. End your reply with one last line: NOTIFY when \
what you found matches the owner's notify rule, else SILENT: and why.";

/// The owner's notify rule for persona `home` (#498): `notify.md`, trimmed; empty until the owner writes one.
#[must_use]
pub fn notify(home: &Home) -> String {
    fs::read_to_string(home.path().join("notify.md"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}
