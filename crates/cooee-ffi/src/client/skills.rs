use cooee_proto::api::{PersonaPanel, SkillName, TeachAsk};

use super::{CooeeClient, safe_path};
use crate::models::PersonaPanelData;
use crate::{FfiError, runtime};

#[uniffi::export]
impl CooeeClient {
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
}
