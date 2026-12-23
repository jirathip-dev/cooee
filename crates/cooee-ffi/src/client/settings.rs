//! Settings v2 calls on [`CooeeClient`]: Sign-ins, inline shed CLI login, Devices, Pairing approvals and Passkeys.

use cooee_proto::Asking;
use cooee_proto::api::{
    AccountRef, DeviceRef, DeviceRename, DeviceRow, Empty, LoginCode, LoginStart, PairAnswer,
    PasskeyRef, PasskeyRow, Said, SignIn,
};
use cooee_proto::logins::View;
use cooee_proto::pairing::{Assertion, Code};

use super::{CooeeClient, safe_path};
use crate::models::{DeviceInfo, LoginScreen, PairAskInfo, PairCodeInfo, PasskeyInfo, SignInRow};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /signins`: every provider account with its state and usage windows.
    pub async fn signins(&self) -> Result<Vec<SignInRow>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let rows: Vec<SignIn> = conn.get("/signins").await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `POST /logins`: asks shed to refresh provider sign-in states and usage windows.
    pub async fn check_logins(&self) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            conn.post("/logins", &Empty {}).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /logins/{provider}`: starts an inline shed CLI login for `account` (or a new account when `add_new`).
    pub async fn login_start(
        &self,
        provider: String,
        account: Option<String>,
        add_new: bool,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "")?;
        let body = LoginStart {
            account,
            new: add_new,
        };
        runtime::run(async move {
            conn.post(&path, &body).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /logins/{provider}`: reads the live shed login terminal's screen, links and state.
    pub async fn login_view(&self, provider: String) -> Result<LoginScreen, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "")?;
        runtime::run(async move {
            let view: View = conn.get(&path).await?.ok()?.decode()?;
            Ok(view.into())
        })
        .await
    }

    /// `POST /logins/{provider}/send`: sends a pasted code or answer into the running login terminal.
    pub async fn login_send(&self, provider: String, text: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "/send")?;
        runtime::run(async move {
            conn.post(&path, &LoginCode { text }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /logins/{provider}/cancel`: cancels the running login terminal.
    pub async fn login_cancel(&self, provider: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "/cancel")?;
        runtime::run(async move {
            conn.post(&path, &Empty {}).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /logins/{provider}/signout`: signs out one account.
    pub async fn login_signout(&self, provider: String, account: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "/signout")?;
        runtime::run(async move {
            conn.post(&path, &AccountRef { account }).await?.ok()?;
            Ok(())
        })
        .await
    }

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
