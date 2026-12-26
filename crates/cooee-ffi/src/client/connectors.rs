use cooee_proto::agents::Agent;
use cooee_proto::api::{
    AccountRef, ConnectorAdd, ConnectorAdded, ConnectorSignIn, ConnectorsSheet, FlowState,
    OwnerClient, SignInStart, TokenPaste,
};
use cooee_proto::mcp::Pick;

use super::{CooeeClient, safe_path};
use crate::models::{
    ConnectorFlowInfo, ConnectorPick, ConnectorSignInInfo, ConnectorsData, PersonaDetail,
};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /connectors`: connected servers and reviewed catalogue entries.
    pub async fn connectors(&self) -> Result<ConnectorsData, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let sheet: ConnectorsSheet = conn.get("/connectors").await?.ok()?.decode()?;
            Ok(sheet.into())
        })
        .await
    }

    /// `POST /connectors`: adds a reviewed catalogue connector to the registry; answers its name.
    pub async fn add_connector(&self, catalogue: String) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let body = ConnectorAdd {
            catalogue,
            url: None,
            name: None,
        };
        runtime::run(async move {
            let added: ConnectorAdded = conn.post("/connectors", &body).await?.ok()?.decode()?;
            Ok(added.name)
        })
        .await
    }

    /// `POST /connectors`: adds a custom MCP server by URL to the registry; answers its name.
    pub async fn add_connector_url(
        &self,
        url: String,
        name: Option<String>,
    ) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let body = ConnectorAdd {
            catalogue: String::new(),
            url: Some(url),
            name,
        };
        runtime::run(async move {
            let added: ConnectorAdded = conn.post("/connectors", &body).await?.ok()?.decode()?;
            Ok(added.name)
        })
        .await
    }

    /// `DELETE /connectors/{name}`: removes a connector and signs out its accounts.
    pub async fn remove_connector(&self, name: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors", &name, "")?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /connectors/{name}/signin`: starts an OAuth or token sign-in flow for `account`, which the owner may have typed (`My work` is `my-work`).
    pub async fn connector_signin(
        &self,
        name: String,
        account: String,
    ) -> Result<ConnectorSignInInfo, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors", &name, "/signin")?;
        let body = ConnectorSignIn {
            account: account.trim().to_lowercase().replace(' ', "-"),
            origin: conn.origin(),
        };
        runtime::run(async move {
            let start: SignInStart = conn.post(&path, &body).await?.ok()?.decode()?;
            Ok(start.into())
        })
        .await
    }

    /// The address a service sends the browser back to, which the owner's own OAuth client must name.
    #[must_use]
    pub fn connector_callback(&self) -> String {
        format!("{}/connectors/callback", self.conn.origin())
    }

    /// `POST /connectors/{name}/token`: submits a pasted token into a token flow.
    pub async fn connector_token(
        &self,
        name: String,
        flow: String,
        value: String,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors", &name, "/token")?;
        let body = TokenPaste { flow, value };
        runtime::run(async move {
            conn.post(&path, &body).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /connectors/{name}/client`: saves the owner's own OAuth client credentials.
    pub async fn connector_client(
        &self,
        name: String,
        id: String,
        secret: Option<String>,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors", &name, "/client")?;
        let body = OwnerClient { id, secret };
        runtime::run(async move {
            conn.post(&path, &body).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /connectors/flows/{flow}`: checks an in-flight connector sign-in flow.
    pub async fn connector_flow(&self, flow: String) -> Result<ConnectorFlowInfo, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors/flows", &flow, "")?;
        runtime::run(async move {
            let state: FlowState = conn.get(&path).await?.ok()?.decode()?;
            Ok(state.into())
        })
        .await
    }

    /// `POST /connectors/{name}/signout`: signs out one account of a connector.
    pub async fn connector_signout(&self, name: String, account: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/connectors", &name, "/signout")?;
        runtime::run(async move {
            conn.post(&path, &AccountRef { account }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `PUT /personas/{id}/connectors`: sets a persona's attached connector picks.
    pub async fn set_persona_connectors(
        &self,
        persona_id: String,
        picks: Vec<ConnectorPick>,
    ) -> Result<PersonaDetail, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/connectors")?;
        let picks: Vec<Pick> = picks.into_iter().map(Into::into).collect();
        runtime::run(async move {
            let agent: Agent = conn.put(&path, &picks).await?.ok()?.decode()?;
            Ok(agent.into())
        })
        .await
    }
}
