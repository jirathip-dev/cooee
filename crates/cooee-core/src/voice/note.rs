//! Voice note helpers (composer v2 #254): filename parsing, recording clock (`0:07,4`), and hold/slide gesture rules.

use serde::{Deserialize, Serialize};

/// Parsed metadata of a voice note audio attachment (`voice-12s.m4a`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceNoteMeta {
    pub filename: String,
    pub seconds: u32,
}

/// Gesture outcome while holding the composer's mic button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlideAction {
    None,
    Cancel,
    Lock,
}

/// Builds the canonical voice note filename for `seconds` (clamped to at least 1s).
#[must_use]
pub fn voice_note_filename(seconds: u32) -> String {
    format!("voice-{}s.m4a", seconds.max(1))
}

/// Recognizes a voice note filename (`voice-12s.m4a` or server-prefixed `<ts>-<idx>-voice-12s.m4a`).
#[must_use]
pub fn parse_voice_note(filename: &str) -> Option<VoiceNoteMeta> {
    let base = filename.rsplit(['/', '\\']).next()?;
    let (stem, ext) = base.rsplit_once('.')?;
    if !matches!(
        ext.to_ascii_lowercase().as_str(),
        "m4a" | "mp4" | "wav" | "caf" | "aac"
    ) {
        return None;
    }
    let tail = stem
        .strip_prefix("voice-")
        .or_else(|| stem.rsplit_once("-voice-").map(|(_, rest)| rest))?;
    let digits = tail.strip_suffix('s')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: u32 = digits.parse().ok()?;
    Some(VoiceNoteMeta {
        filename: filename.to_owned(),
        seconds: seconds.max(1),
    })
}

/// Formats `tenths` of a second as the composer's recording clock (`0:07,4` per `docs/design/composer-v2`).
#[must_use]
pub fn voice_note_clock(tenths: u32) -> String {
    let total_secs = tenths / 10;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    let frac = tenths % 10;
    format!("{mins}:{secs:02},{frac}")
}

/// Formats `seconds` as `m:ss` (used in call screen and voice bubble playback).
#[must_use]
pub fn voice_mm_ss(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Maps a drag offset `(dx, dy)` while holding the mic button into cancel (slide left) or lock (slide up).
#[must_use]
pub fn voice_note_slide(dx: f32, dy: f32) -> SlideAction {
    const CANCEL_LEFT: f32 = -90.0;
    const LOCK_UP: f32 = -70.0;
    if dx <= CANCEL_LEFT && dx.abs() >= dy.abs() {
        SlideAction::Cancel
    } else if dy <= LOCK_UP && dy.abs() > dx.abs() {
        SlideAction::Lock
    } else {
        SlideAction::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_note_filename_round_trips_and_handles_server_prefix() {
        let name = voice_note_filename(12);
        assert_eq!(name, "voice-12s.m4a");
        assert_eq!(
            parse_voice_note(&name),
            Some(VoiceNoteMeta {
                filename: "voice-12s.m4a".into(),
                seconds: 12
            })
        );
        assert_eq!(
            parse_voice_note("1700000000000-0-voice-7s.m4a").map(|m| m.seconds),
            Some(7)
        );
        assert_eq!(parse_voice_note("deck.pdf"), None);
        assert_eq!(parse_voice_note("voice-abc.m4a"), None);
    }

    #[test]
    fn clock_and_slide_thresholds_match_composer_v2_spec() {
        assert_eq!(voice_note_clock(74), "0:07,4");
        assert_eq!(voice_note_clock(605), "1:00,5");
        assert_eq!(voice_mm_ss(12), "0:12");
        assert_eq!(voice_mm_ss(252), "4:12");
        assert_eq!(voice_note_slide(-95.0, -10.0), SlideAction::Cancel);
        assert_eq!(voice_note_slide(-10.0, -75.0), SlideAction::Lock);
        assert_eq!(voice_note_slide(-40.0, -30.0), SlideAction::None);
    }
}
