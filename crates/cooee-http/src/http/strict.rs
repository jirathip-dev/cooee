use axum::extract::{FromRequest, Request};
use serde::de::DeserializeOwned;

use super::{ApiError, Result, body, decoded};

pub(crate) struct Strict<T>(pub(crate) T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for Strict<T> {
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self> {
        let bytes = body(req, state).await?;
        let value = decoded(&bytes)?;
        let unknown = cooee_core::unknown_keys::<T>(decoded(&bytes)?)
            .map_err(|e| ApiError::bad_request(format!("invalid body: {e}")))?;
        if let Some(k) = unknown.first() {
            return Err(ApiError::bad_request(format!("unknown field `{k}`")));
        }
        Ok(Self(value))
    }
}
