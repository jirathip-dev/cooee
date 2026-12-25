use cooee_proto::api::{RoutineDraft, RoutineKey, RoutineSave, RoutineSheet};
use cooee_proto::routines::Edit as RoutineEdit;

use super::{CooeeClient, safe_path};
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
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

    /// `GET /threads/{id}/routine`: the sheet of a new routine for chat `thread`'s bot.
    pub async fn new_routine(&self, thread: String) -> Result<RoutineSheet, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/threads", &thread, "/routine")?;
        runtime::run(async move { conn.get(&path).await?.ok()?.decode() }).await
    }

    /// `POST /threads/{id}/routine`: makes a routine in chat `thread`, answering its sheet.
    pub async fn create_routine(
        &self,
        thread: String,
        draft: RoutineDraft,
    ) -> Result<RoutineSheet, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/threads", &thread, "/routine")?;
        runtime::run(async move { conn.post(&path, &draft).await?.ok()?.decode() }).await
    }

    /// `GET /routines/{id}`: a routine's sheet, with its last runs.
    pub async fn routine(&self, id: String) -> Result<RoutineSheet, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/routines", &id, "")?;
        runtime::run(async move { conn.get(&path).await?.ok()?.decode() }).await
    }

    /// `PUT /routines/{id}`: saves a routine as `draft`, running when `on`.
    pub async fn save_routine(
        &self,
        id: String,
        draft: RoutineDraft,
        on: bool,
    ) -> Result<RoutineSheet, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/routines", &id, "")?;
        let save = RoutineSave { draft, on };
        runtime::run(async move { conn.put(&path, &save).await?.ok()?.decode() }).await
    }

    /// `GET /routines/{id}/key`: the key a webhook routine's sender signs with.
    pub async fn routine_key(&self, id: String) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/routines", &id, "/key")?;
        runtime::run(async move {
            let key: RoutineKey = conn.get(&path).await?.ok()?.decode()?;
            Ok(key.key)
        })
        .await
    }
}
