use cooee_proto::api::{FetchedSkill, PersonaPanel, SkillDraft, SkillLink, SkillName, TeachAsk};

use super::{CooeeClient, safe_path};
use crate::models::{LinkedSkill, PersonaPanelData};
use crate::{FfiError, runtime};

fn skill_path(persona_id: &str, name: &str) -> Result<String, FfiError> {
    let tail = safe_path("/skills", name, "")?;
    safe_path("/personas", persona_id, &tail)
}

#[uniffi::export]
impl CooeeClient {
    /// `GET /personas/{id}/skills/{name}`: one skill with its text.
    pub async fn skill(&self, persona_id: String, name: String) -> Result<SkillDraft, FfiError> {
        let conn = self.conn.clone();
        let path = skill_path(&persona_id, &name)?;
        runtime::run(async move { conn.get(&path).await?.ok()?.decode() }).await
    }

    /// `PUT /personas/{id}/skills/{name}`: puts `draft` in place of the skill `name`, under a new name if it has one.
    pub async fn save_skill(
        &self,
        persona_id: String,
        name: String,
        draft: SkillDraft,
    ) -> Result<SkillDraft, FfiError> {
        let conn = self.conn.clone();
        let path = skill_path(&persona_id, &name)?;
        runtime::run(async move { conn.put(&path, &draft).await?.ok()?.decode() }).await
    }

    /// `DELETE /personas/{id}/skills/{name}`: removes a skill.
    pub async fn delete_skill(&self, persona_id: String, name: String) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = skill_path(&persona_id, &name)?;
        runtime::run(async move {
            conn.delete(&path).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `POST /personas/{id}/skill-link`: reads the skill at `link` without saving it.
    pub async fn read_skill_link(
        &self,
        persona_id: String,
        link: String,
    ) -> Result<LinkedSkill, FfiError> {
        let ask = SkillLink { link, commit: None };
        self.skill_link(persona_id, ask).await
    }

    /// `POST /personas/{id}/skill-link`: saves `shown` as it was read.
    pub async fn add_linked_skill(
        &self,
        persona_id: String,
        shown: LinkedSkill,
    ) -> Result<LinkedSkill, FfiError> {
        let ask = SkillLink {
            link: shown.link,
            commit: Some(shown.commit),
        };
        self.skill_link(persona_id, ask).await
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
}

impl CooeeClient {
    async fn skill_link(
        &self,
        persona_id: String,
        ask: SkillLink,
    ) -> Result<LinkedSkill, FfiError> {
        let conn = self.conn.clone();
        let path = safe_path("/personas", &persona_id, "/skill-link")?;
        runtime::run(async move {
            let got: FetchedSkill = conn.post(&path, &ask).await?.ok()?.decode()?;
            Ok(LinkedSkill::new(ask.link, got))
        })
        .await
    }
}
