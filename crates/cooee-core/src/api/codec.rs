//! The codec boundary: every `/api/v1/*` body and SSE event's data is [`encode`]d and [`decode`]d here, so the wire
//! format (JSON today) is one swap away from a binary codec (`postcard`, CBOR) and no caller names `serde_json`.

use serde::{Serialize, de::DeserializeOwned};

/// The media type of an encoded body.
pub const CONTENT_TYPE: &str = "application/json";

/// Why a value didn't encode or a body didn't decode.
#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct CodecError(String);

impl CodecError {
    pub(crate) const fn new(why: String) -> Self {
        Self(why)
    }
}

/// `value` as a body.
pub fn encode<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, CodecError> {
    serde_json::to_vec(value).map_err(|e| CodecError(e.to_string()))
}

/// `value` as text: an SSE event's data line (it never holds a raw newline).
pub fn encode_text<T: Serialize + ?Sized>(value: &T) -> Result<String, CodecError> {
    serde_json::to_string(value).map_err(|e| CodecError(e.to_string()))
}

/// The `T` in `body`.
pub fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, CodecError> {
    serde_json::from_slice(body).map_err(|e| CodecError(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Turn;

    #[test]
    fn a_value_round_trips_and_its_text_is_one_line() {
        let turn = Turn {
            state: "working".to_owned(),
            note: Some("two\nlines".to_owned()),
            ..Turn::default()
        };
        let text = encode_text(&turn).unwrap();
        assert!(!text.contains('\n'), "{text}");
        let back: Turn = decode(&encode(&turn).unwrap()).unwrap();
        assert_eq!(back, turn);
    }

    #[test]
    fn a_body_that_is_not_the_type_is_an_error() {
        assert!(decode::<Turn>(b"[1,2]").is_err());
    }
}
