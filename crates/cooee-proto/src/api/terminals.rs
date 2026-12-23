//! The Shed Terminal wire types (`/terminals/*`): running shells and agent terminals, starting and closing an
//! owner shell, typing, pressing keys, resizing, reading a screen snapshot, and streaming screen updates.

use serde::{Deserialize, Serialize};

use crate::shed_proto::ScreenUpdate;

/// One running shed terminal as `GET /terminals` lists it: the owner's shells take keys, agents' are read-only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalShell {
    /// Its shed name.
    pub name: String,
    /// Whether this is an owner shell (`cooee.owner = "1"`).
    pub owner: bool,
    /// The command line it runs.
    #[serde(default)]
    pub cmd: String,
    /// Its reported agent state, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

/// A newly created (or targeted) terminal's name (`POST /terminals/shell`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalNamed {
    /// Its shed name.
    pub terminal: String,
}

/// Text typed into an owner shell (`POST /terminals/{name}/input`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalInput {
    /// The text to send.
    pub text: String,
}

/// Named keys pressed in an owner shell (`POST /terminals/{name}/keys`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalKeys {
    /// shed key names (`enter`, `esc`, `tab`, `backspace`, `up`, `down`, `left`, `right`, `ctrl+c`, …).
    pub keys: Vec<String>,
}

/// Columns and rows for `POST /terminals/{name}/resize`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalResize {
    /// Columns (1..=500).
    pub cols: u16,
    /// Rows (1..=500).
    pub rows: u16,
}

/// One row of a terminal update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalLine {
    /// The 0-based row index.
    pub row: u16,
    /// The row's plain text.
    pub text: String,
}

/// One screen update over `GET /terminals/{name}/watch` or initial snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalUpdate {
    /// Whether every row is replaced (`true` on first frame and after a resize).
    pub full: bool,
    /// Total rows on screen.
    pub rows: u16,
    /// Total columns on screen.
    pub cols: u16,
    /// Cursor row, 0-based.
    pub cursor_row: u16,
    /// Cursor column, 0-based.
    pub cursor_col: u16,
    /// The changed rows.
    pub lines: Vec<TerminalLine>,
}

impl From<ScreenUpdate> for TerminalUpdate {
    fn from(u: ScreenUpdate) -> Self {
        let lines = u
            .lines
            .into_iter()
            .map(|l| TerminalLine {
                row: l.row,
                text: l.runs.into_iter().map(|r| r.text).collect(),
            })
            .collect();
        Self {
            full: u.full,
            rows: u.rows,
            cols: u.cols,
            cursor_row: u.cursor[0],
            cursor_col: u.cursor[1],
            lines,
        }
    }
}

/// A plain screen snapshot (`GET /terminals/{name}/screen`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalScreen {
    /// The screen's text lines.
    pub lines: Vec<String>,
}
