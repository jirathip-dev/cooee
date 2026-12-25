use cooee_proto::api::NoteText;
use cooee_proto::memory::Note;

use super::{CooeeClient, safe_path};
use crate::models::MemoryNote;
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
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

    /// `PUT /personas/{id}/memory/{note_id}`: puts `text` in place of one memory note.
    pub async fn edit_memory(
        &self,
        persona_id: String,
        note_id: String,
        text: String,
    ) -> Result<Option<MemoryNote>, FfiError> {
        let conn = self.conn.clone();
        let tail = safe_path("/memory", &note_id, "")?;
        let path = safe_path("/personas", &persona_id, &tail)?;
        runtime::run(async move {
            let note: Option<Note> = conn.put(&path, &NoteText { text }).await?.ok()?.decode()?;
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
}
