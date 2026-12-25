use cooee_proto::Asking;
use cooee_proto::api::{
    DeviceRef, DeviceRename, DeviceRow, Empty, PairAnswer, PasskeyRef, PasskeyRow, Said,
};
use cooee_proto::pairing::{Assertion, Code};

use super::CooeeClient;
use crate::models::{DeviceInfo, PairAskInfo, PairCodeInfo, PasskeyInfo};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /devices`: all paired devices.
    pub async fn devices(&self) -> Result<Vec<DeviceInfo>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let rows: Vec<DeviceRow> = conn.get("/devices").await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /devices/rename`: renames a paired device; answers the saved name.
    pub async fn rename_device(&self, id: String, label: String) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let said: Said = conn
                .post("/devices/rename", &DeviceRename { id, label })
                .await?
                .ok()?
                .decode()?;
            Ok(said.text)
        })
        .await
    }

    /// `POST /devices/remove`: removes (or unpairs) a paired device.
    pub async fn remove_device(&self, id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            conn.post("/devices/remove", &DeviceRef { id })
                .await?
                .ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /pair/asks`: pending pairing requests waiting for Face ID approval.
    pub async fn pair_asks(&self) -> Result<Vec<PairAskInfo>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let rows: Vec<Asking> = conn.get("/pair/asks").await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /pair/answer`: approves (with passkey assertion) or declines a pending pairing request.
    pub async fn pair_answer(
        &self,
        id: String,
        yes: bool,
        passkey: Option<Assertion>,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let body = PairAnswer { id, yes, passkey };
        runtime::run(async move {
            conn.post("/pair/answer", &body).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /devices/pair`: opens a fresh 6-digit pairing code and QR link.
    pub async fn open_pair_code(&self) -> Result<PairCodeInfo, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let code: Code = conn
                .post("/devices/pair", &Empty {})
                .await?
                .ok()?
                .decode()?;
            Ok(code.into())
        })
        .await
    }

    /// `GET /passkeys`: lists registered passkeys.
    pub async fn passkeys(&self) -> Result<Vec<PasskeyInfo>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let rows: Vec<PasskeyRow> = conn.get("/passkeys").await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /passkeys/remove`: removes a registered passkey.
    pub async fn remove_passkey(&self, id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            conn.post("/passkeys/remove", &PasskeyRef { id })
                .await?
                .ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /passkey/signin`: signs this device in with a passkey and keeps the cookie token.
    pub async fn passkey_signin(&self, assertion: Assertion) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let reply = conn.post("/passkey/signin", &assertion).await?.ok()?;
            let token = reply.paired_token()?;
            conn.keep(Some(&token));
            Ok(token)
        })
        .await
    }
}
