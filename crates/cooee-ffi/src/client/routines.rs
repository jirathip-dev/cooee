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
}
