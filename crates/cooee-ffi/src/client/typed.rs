use serde::{Serialize, de::DeserializeOwned};

use super::CooeeClient;
use crate::{FfiError, runtime};

impl CooeeClient {
    /// `GET path` (below `/api/v1`), its `2xx` answer decoded as `T`; any other status is its refusal.
    pub async fn get_typed<T>(&self, path: &str) -> Result<T, FfiError>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let (conn, path) = (self.conn.clone(), path.to_owned());
        runtime::run(async move { conn.get(&path).await?.ok()?.decode() }).await
    }

    /// `POST path` (below `/api/v1`) with `body`, its `2xx` answer decoded as `T`; any other status is its refusal.
    pub async fn post_typed<B, T>(&self, path: &str, body: B) -> Result<T, FfiError>
    where
        B: Serialize + Send + Sync + 'static,
        T: DeserializeOwned + Send + 'static,
    {
        let (conn, path) = (self.conn.clone(), path.to_owned());
        runtime::run(async move { conn.post(&path, &body).await?.ok()?.decode() }).await
    }

    /// `PUT path` (below `/api/v1`) with `body`, its `2xx` answer decoded as `T`; any other status is its refusal.
    pub async fn put_typed<B, T>(&self, path: &str, body: B) -> Result<T, FfiError>
    where
        B: Serialize + Send + Sync + 'static,
        T: DeserializeOwned + Send + 'static,
    {
        let (conn, path) = (self.conn.clone(), path.to_owned());
        runtime::run(async move { conn.put(&path, &body).await?.ok()?.decode() }).await
    }
}
