use cooee_proto::activity::Overview;
use cooee_proto::api::{ActivityToken, ApnsToken, Empty, Here, Said};

use super::CooeeClient;
use crate::models::{ApnsEnvironment, GlanceOverview};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /glance`: asks, blocked lanes, and running turns for widgets and App Intents.
    pub async fn glance(&self) -> Result<GlanceOverview, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let overview: Overview = conn.get("/glance").await?.ok()?.decode()?;
            Ok(overview.into())
        })
        .await
    }

    /// `POST /island` when `present` (Mac unlocked), `DELETE /island` when gone (Mac locked/asleep so iPhone Live Activity takes over).
    pub async fn island(&self, present: bool) -> Result<GlanceOverview, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let reply = if present {
                conn.post("/island", &Empty {}).await?
            } else {
                conn.delete("/island").await?
            };
            let overview: Overview = reply.ok()?.decode()?;
            Ok(overview.into())
        })
        .await
    }

    /// `POST /notifications/here` while the owner uses this Mac (again within 20 s), `DELETE` once they left (`None`): meanwhile its alerts, and replies in the chat in front, skip the phones.
    pub async fn mac_here(&self, here: Option<Here>) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let reply = match here {
                Some(here) => conn.post("/notifications/here", &here).await?,
                None => conn.delete("/notifications/here").await?,
            };
            let said: Said = reply.ok()?.decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `POST /push/apns`: registers this device's APNs hex token for alerts.
    pub async fn register_apns(
        &self,
        token: String,
        env: Option<ApnsEnvironment>,
    ) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let body = ApnsToken {
            token,
            env: env.map(Into::into),
        };
        runtime::run(async move {
            let said: Said = conn.post("/push/apns", &body).await?.ok()?.decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `DELETE /push/apns`: unregisters this device's APNs hex token.
    pub async fn unregister_apns(
        &self,
        token: String,
        env: Option<ApnsEnvironment>,
    ) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let body = ApnsToken {
            token,
            env: env.map(Into::into),
        };
        runtime::run(async move {
            let said: Said = conn
                .delete_body("/push/apns", &body)
                .await?
                .ok()?
                .decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `POST /push/activity`: registers a push-to-start token (`activity == None`) or a Live Activity update token.
    pub async fn register_activity(
        &self,
        token: String,
        activity: Option<String>,
        env: Option<ApnsEnvironment>,
    ) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let body = ActivityToken {
            token,
            activity,
            env: env.map(Into::into),
        };
        runtime::run(async move {
            let said: Said = conn.post("/push/activity", &body).await?.ok()?.decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `DELETE /push/activity`: forgets this device's Live Activity tokens, when it leaves the server.
    pub async fn unregister_activity(&self) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let said: Said = conn.delete("/push/activity").await?.ok()?.decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `GET /push/endpoints`: push endpoints currently registered for this device.
    pub async fn push_endpoints(&self) -> Result<Vec<String>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move { conn.get("/push/endpoints").await?.ok()?.decode() }).await
    }

    /// `POST /push/test`: sends a test alert to this device.
    pub async fn push_test(&self) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let said: Said = conn.post("/push/test", &Empty {}).await?.ok()?.decode()?;
            Ok(said.text)
        })
        .await
    }
}
