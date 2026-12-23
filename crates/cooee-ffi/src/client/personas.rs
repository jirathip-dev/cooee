//! Persona, Panel, Agent Picker, Memory, Skills and Routines calls on [`CooeeClient`].

use cooee_proto::agents::Agent;
use cooee_proto::api::{AgentRow, ModelList, NoteText, PersonaPanel, SkillName, TeachAsk};
use cooee_proto::mcp::Pick;
use cooee_proto::memory::Note;
use cooee_proto::routines::Edit as RoutineEdit;

use super::{CooeeClient, safe_path};
use crate::models::{
    AgentOption, ConnectorPick, MemoryNote, ModelOffer, PersonaDetail, PersonaPanelData,
};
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

    /// `POST /personas/{id}/memory`: adds a memory note.
    pub async fn add_memory(
        &self,
        persona_id: String,
        text: String,
    ) -> Result<Option<MemoryNote>, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/memory")?;
        runtime::run(async move {
            let note: Option<Note> = conn.post(&path, &NoteText { text }).await?.ok()?.decode()?;
            Ok(note.map(Into::into))
        })
        .await
    }

    /// `DELETE /personas/{id}/memory/{note_id}`: forgets one memory note.
    pub async fn delete_memory(&self, persona_id: String, note_id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let tail = safe_path("/memory", &note_id, "")?;
        let path = safe_path("/personas", &persona_id, &tail)?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `DELETE /personas/{id}/memory`: clears all notes for a persona.
    pub async fn clear_memory(&self, persona_id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/memory")?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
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

    /// `POST /personas/{id}/library`: installs a skill from the library onto a persona.
    pub async fn add_library_skill(
        &self,
        persona_id: String,
        name: String,
    ) -> Result<PersonaPanelData, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/library")?;
        runtime::run(async move {
            let panel: PersonaPanel = conn
                .post(&path, &SkillName { name })
                .await?
                .ok()?
                .decode()?;
            Ok(panel.into())
        })
        .await
    }

    /// `POST /personas/{id}/teach`: asks the persona in `thread` to draft a skill or routine.
    pub async fn teach_persona(
        &self,
        persona_id: String,
        thread: String,
        action: String,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/teach")?;
        runtime::run(async move {
            conn.post(&path, &TeachAsk { action, thread }).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /routines/{id}`: pauses or resumes a routine.
    pub async fn set_routine_paused(&self, id: String, paused: bool) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/routines", &id, "")?;
        let edit = RoutineEdit {
            paused: Some(paused),
            ..RoutineEdit::default()
        };
        runtime::run(async move {
            conn.post(&path, &edit).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `DELETE /routines/{id}`: removes a routine.
    pub async fn delete_routine(&self, id: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/routines", &id, "")?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }
}
