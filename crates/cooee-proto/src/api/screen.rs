use serde::{Deserialize, Serialize};

/// The most steps one request carries.
pub const STEPS: usize = 200;

/// One thing the owner did on a bot’s screen: positions are in its 1280 by 800 pixels, `by` is notches down (up when negative), and a key goes by name, such as `Enter` or `Copy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Step {
    Move { x: i32, y: i32 },
    Down,
    Up,
    Scroll { by: i32 },
    Text { text: String },
    Key { key: String },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{decode, encode};

    #[test]
    fn steps_read_as_the_apps_and_the_computer_write_them() {
        let said = br#"[{"do":"move","x":3,"y":4},{"do":"down"},{"do":"text","text":"hi"}]"#;
        let steps: Vec<Step> = decode(said).unwrap();
        assert_eq!(steps[0], Step::Move { x: 3, y: 4 });
        assert_eq!(encode(&steps).unwrap(), said);
        assert!(decode::<Vec<Step>>(br#"[{"do":"shell"}]"#).is_err());
    }
}
