//! Voice and attachment calls on [`CooeeClient`]: `POST /threads/{id}/send|queue` with `via: voice`,
//! `GET /threads/{id}/files/{name}` for voice note playback, and `GET /speech` for the model/voice catalog.

use cooee_proto::Via;
use cooee_proto::api::{Message, Tag};
use cooee_voice;

use super::CooeeClient;
use super::threads::thread_path;
use crate::voice::SpeechCatalog;
use crate::{FfiError, runtime};

/// Maximum downloaded attachment size (16 MiB) for voice note audio playback.
const MAX_FILE_BYTES: usize = 16 << 20;

fn safe_file_name(name: &str) -> Result<&str, FfiError> {
    let ok = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if !ok {
        return Err(FfiError::BadUrl {
            url: format!("/files/{name}"),
        });
    }
    Ok(name)
}

#[uniffi::export]
impl CooeeClient {
    /// Sends or queues a spoken voice turn (`via: "voice"`) on `thread` so the server prepends the spoken hint.
    pub async fn say(
        &self,
        thread: String,
        text: String,
        random_id: String,
        queue: bool,
    ) -> Result<(), FfiError> {
        let conn = self.conn.clone();
        let path = thread_path(&thread, if queue { "/queue" } else { "/send" })?;
        let random_id =
            Tag::try_from(random_id).map_err(|why| FfiError::Local { why: why.into() })?;
        let body = Message {
            text,
            random_id,
            files: Vec::new(),
            via: Some(Via::Voice),
        };
        runtime::run(async move {
            conn.post(&path, &body).await?.ok()?;
            Ok(())
        })
        .await
    }

    /// `GET /threads/{id}/files/{name}`: downloads an attachment (such as a `.m4a` voice note) for playback.
    pub async fn file(&self, thread: String, name: String) -> Result<Vec<u8>, FfiError> {
        let conn = self.conn.clone();
        let name = safe_file_name(&name)?;
        let path = thread_path(&thread, &format!("/files/{name}"))?;
        runtime::run(async move { conn.get_bytes(&path, MAX_FILE_BYTES).await }).await
    }

    /// `GET /speech`: fetches the server's `WhisperKit` STT models, streaming TTS/Kokoro voices, and silence pause.
    pub async fn speech_catalog(&self) -> Result<SpeechCatalog, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let catalog: cooee_voice::SpeechCatalog = conn.get("/speech").await?.ok()?.decode()?;
            Ok(catalog.into())
        })
        .await
    }
}
