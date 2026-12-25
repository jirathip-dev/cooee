use cooee_proto::api::{AccountRef, Empty, LoginCode, LoginStart, SignIn};
use cooee_proto::logins::View;

use super::{CooeeClient, safe_path};
use crate::models::{LoginScreen, SignInRow};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /signins`: every provider account with its state and the week's use.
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

    /// `POST /logins/{provider}`: opens a sign-in for `account` (or a new account when `add_new`).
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

    /// `GET /logins/{provider}`: where the open sign-in stands.
    pub async fn login_view(&self, provider: String) -> Result<LoginScreen, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "")?;
        runtime::run(async move {
            let view: View = conn.get(&path).await?.ok()?.decode()?;
            Ok(LoginScreen::new(&provider, view))
        })
        .await
    }

    /// `POST /logins/{provider}/send`: hands the open sign-in the code or address the owner pasted.
    pub async fn login_send(&self, provider: String, text: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/logins", &provider, "/send")?;
        runtime::run(async move {
            conn.post(&path, &LoginCode { text }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /logins/{provider}/cancel`: cancels the open sign-in.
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
}
