use cooee_proto::agents::Agent;
use cooee_proto::api::{AgentRow, ModelList, PersonaPanel};

use super::{CooeeClient, safe_path};
use crate::models::{AgentOption, ModelOffer, PersonaDetail, PersonaPanelData};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
    /// `GET /personas`: every persona's full configuration.
    pub async fn personas(&self) -> Result<Vec<PersonaDetail>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let list: Vec<Agent> = conn.get("/personas").await?.ok()?.decode()?;
            Ok(list.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `GET /personas/{id}`: one persona's full configuration.
    pub async fn persona(&self, id: String) -> Result<PersonaDetail, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &id, "")?;
        runtime::run(async move {
            let agent: Agent = conn.get(&path).await?.ok()?.decode()?;
            Ok(agent.into())
        })
        .await
    }

    /// `POST /personas` (new when `id` is empty) or `PUT /personas/{id}`: saves persona edits.
    pub async fn save_persona(&self, draft: PersonaDetail) -> Result<PersonaDetail, FfiError> {
        let conn = self.conn.clone();
        let is_new = draft.id.is_empty();
        let path = if is_new {
            "/personas".to_owned()
        } else {
            safe_path("/personas", &draft.id, "")?
        };
        let body = draft.into_agent();
        runtime::run(async move {
            let reply = if is_new {
                conn.post(&path, &body).await?
            } else {
                conn.put(&path, &body).await?
            };
            let saved: Agent = reply.ok()?.decode()?;
            Ok(saved.into())
        })
        .await
    }

    /// `DELETE /personas/{id}`: removes a persona.
    pub async fn delete_persona(&self, id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &id, "")?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /personas/{id}/panel`: routines, memory, skills, library and teach actions.
    pub async fn persona_panel(&self, id: String) -> Result<PersonaPanelData, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &id, "/panel")?;
        runtime::run(async move {
            let panel: PersonaPanel = conn.get(&path).await?.ok()?.decode()?;
            Ok(panel.into())
        })
        .await
    }

    /// `GET /agents`: installed ACP agents with gaps, efforts and sign-in state.
    pub async fn agents(&self) -> Result<Vec<AgentOption>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let rows: Vec<AgentRow> = conn.get("/agents").await?.ok()?.decode()?;
            Ok(rows.into_iter().map(Into::into).collect())
        })
        .await
    }

    /// `GET /models`: models reported per agent/account.
    pub async fn models(&self) -> Result<Vec<ModelOffer>, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let lists: Vec<ModelList> = conn.get("/models").await?.ok()?.decode()?;
            Ok(lists.into_iter().map(Into::into).collect())
        })
        .await
    }
}
