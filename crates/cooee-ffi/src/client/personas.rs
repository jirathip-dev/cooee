use cooee_proto::agents::Agent;
use cooee_proto::api::{AgentRow, ModelList, PersonaPanel};

use super::{CooeeClient, safe_path};
use crate::models::{AgentOption, BotDraft, BotSheet, ModelOffer, PersonaDetail, PersonaPanelData};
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

    /// What the New bot sheet (`id` none) or bot `id`'s Edit sheet opens with.
    pub async fn bot_sheet(&self, id: Option<String>) -> Result<BotSheet, FfiError> {
        let agents: Vec<AgentRow> = self.get_typed("/agents").await?;
        let models: Vec<ModelList> = self.get_typed("/models").await?;
        if let Some(id) = id {
            let path = safe_path("/personas", &id, "/panel")?;
            let panel: PersonaPanel = self.get_typed(&path).await?;
            return Ok(BotSheet::edit(&panel, &agents, &models));
        }
        let bots: Vec<Agent> = self.get_typed("/personas").await?;
        Ok(BotSheet::blank(&bots, &agents, &models))
    }

    /// Makes the bot `now` describes, or changes only what differs from `was` on the one it names.
    pub async fn save_bot(&self, was: BotDraft, now: BotDraft) -> Result<PersonaDetail, FfiError> {
        let saved = if now.id.is_empty() {
            let mut bot = Agent::default();
            now.write(&BotDraft::default(), &mut bot);
            self.post_typed("/personas", bot).await?
        } else {
            let id = now.id.clone();
            self.edit_bot(&id, |bot| now.write(&was, bot)).await?
        };
        Ok(saved.into())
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
