use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use cooee_proto::api::{
    Act, Approve, Challenge, Created, Empty, File, Home, Message, ModelPick, QueuedRef, ReadMark,
    Slice, Start, Tag,
};
use cooee_proto::pairing::{Assertion, NewPasskey};
use cooee_proto::{Item, Queued};

use super::{Conn, CooeeClient};
use crate::models::{CardAnswer, ChatItem, QueuedMessage, Sessions, ThreadPage};
use crate::{FfiError, runtime};

pub(crate) fn thread_path(id: &str, rest: &str) -> Result<String, FfiError> {
    let fits = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if id.is_empty() || id.starts_with('.') || !id.chars().all(fits) {
        return Err(FfiError::BadUrl {
            url: format!("/threads/{id}"),
        });
    }
    Ok(format!("/threads/{id}{rest}"))
}

fn tag(random_id: String) -> Result<Tag, FfiError> {
    Tag::try_from(random_id).map_err(|why| FfiError::Local { why: why.into() })
}

/// A file sent with a message: its name and its bytes.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Attachment {
    pub name: String,
    pub data: Vec<u8>,
}

fn files(files: Vec<Attachment>) -> Vec<File> {
    files
        .into_iter()
        .map(|f| File {
            name: f.name,
            data: B64.encode(f.data),
        })
        .collect()
}

fn message(text: String, random_id: String, sent: Vec<Attachment>) -> Result<Message, FfiError> {
    Ok(Message {
        text,
        random_id: tag(random_id)?,
        files: files(sent),
        via: None,
    })
}

async fn queue_call(
    conn: Conn,
    path: String,
    body: impl serde::Serialize + Send + Sync + 'static,
) -> Result<Vec<QueuedMessage>, FfiError> {
    runtime::run(async move {
        let q: Vec<Queued> = conn.post(&path, &body).await?.ok()?.decode()?;
        Ok(q.into_iter().map(Into::into).collect())
    })
    .await
}

async fn unit_call(
    conn: Conn,
    path: String,
    body: impl serde::Serialize + Send + Sync + 'static,
) -> Result<(), FfiError> {
    runtime::run(async move {
        conn.post(&path, &body).await?.ok()?;
        Ok(())
    })
    .await
}

#[uniffi::export]
impl CooeeClient {
    /// `GET /home`: the Sessions screen.
    pub async fn sessions(&self) -> Result<Sessions, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            let home: Home = conn.get("/home").await?.ok()?.decode()?;
            let now = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
            let now = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
            Ok(Sessions::new(&home, now))
        })
        .await
    }

    /// `GET /threads/{id}/messages`: the newest `before` items (at most 500), or those before `around`.
    pub async fn page(
        &self,
        thread: String,
        around: Option<u64>,
        before: u32,
    ) -> Result<ThreadPage, FfiError> {
        let conn = self.conn.clone();
        let around = around.map_or_default(|at| format!("&around={at}"));
        let query = format!("?before={}{around}", before.min(500));
        let path = thread_path(&thread, &format!("/messages{query}"))?;
        runtime::run(async move {
            let slice: Slice = conn.get(&path).await?.ok()?.decode()?;
            ThreadPage::new(slice)
        })
        .await
    }

    /// `POST /threads`: a new chat with `persona` (empty: a plain `agent` thread), its first message keyed `random_id`; answers its id.
    pub async fn start(
        &self,
        persona: String,
        agent: String,
        text: String,
        random_id: String,
        files: Vec<Attachment>,
    ) -> Result<String, FfiError> {
        let conn = self.conn.clone();
        let start = Start {
            agent,
            folder: std::path::PathBuf::new(),
            text,
            random_id: tag(random_id)?,
            account: None,
            background: true,
            profile: (!persona.is_empty()).then_some(persona),
            model: String::new(),
            effort: String::new(),
            setup: false,
            files: self::files(files),
        };
        runtime::run(async move {
            let created: Created = conn.post("/threads", &start).await?.ok()?.decode()?;
            Ok(created.id)
        })
        .await
    }

    /// `POST /threads/{id}/send`: the message as the next turn; answers its item.
    pub async fn send(
        &self,
        thread: String,
        text: String,
        random_id: String,
        files: Vec<Attachment>,
    ) -> Result<ChatItem, FfiError> {
        let conn = self.conn.clone();
        let path = thread_path(&thread, "/send")?;
        let body = message(text, random_id, files)?;
        runtime::run(async move {
            let item: Item = conn.post(&path, &body).await?.ok()?.decode()?;
            ChatItem::new(&item)
        })
        .await
    }

    /// `POST /threads/{id}/queue`: the message waits behind the turn; answers the queue.
    pub async fn queue(
        &self,
        thread: String,
        text: String,
        random_id: String,
        files: Vec<Attachment>,
    ) -> Result<Vec<QueuedMessage>, FfiError> {
        let path = thread_path(&thread, "/queue")?;
        queue_call(self.conn.clone(), path, message(text, random_id, files)?).await
    }

    /// `POST /threads/{id}/unqueue`: takes a queued message back (remove, or edit); answers the queue.
    pub async fn unqueue(
        &self,
        thread: String,
        random_id: String,
    ) -> Result<Vec<QueuedMessage>, FfiError> {
        let path = thread_path(&thread, "/unqueue")?;
        queue_call(self.conn.clone(), path, QueuedRef { random_id }).await
    }

    /// `POST /threads/{id}/steer`: sends a queued message now, into the turn; answers the queue.
    pub async fn send_now(
        &self,
        thread: String,
        random_id: String,
    ) -> Result<Vec<QueuedMessage>, FfiError> {
        let path = thread_path(&thread, "/steer")?;
        queue_call(self.conn.clone(), path, QueuedRef { random_id }).await
    }

    /// `POST /threads/{id}/cancel`: stops the turn.
    pub async fn stop(&self, thread: String) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/cancel")?;
        unit_call(self.conn.clone(), path, Empty {}).await
    }

    /// `POST /passkey/challenge`: a fresh challenge and the saved passkeys' credential ids.
    pub async fn passkey_challenge(&self) -> Result<Challenge, FfiError> {
        let conn = self.conn.clone();
        runtime::run(async move {
            conn.post("/passkey/challenge", &Empty {})
                .await?
                .ok()?
                .decode()
        })
        .await
    }

    /// `POST /passkeys`: saves a device passkey created for a challenge.
    pub async fn register_passkey(&self, passkey: NewPasskey) -> Result<(), FfiError> {
        unit_call(self.conn.clone(), "/passkeys".into(), passkey).await
    }

    /// `POST /threads/{id}/approve`: answers card `item` with `option` (and a secret's or a thread pick's `value`, plus a Face ID passkey `Assertion` when the option requires proof).
    pub async fn answer(
        &self,
        thread: String,
        item: u64,
        option: String,
        value: Option<String>,
        passkey: Option<Assertion>,
    ) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/approve")?;
        let body = Approve {
            item,
            option,
            value,
            passkey,
        };
        unit_call(self.conn.clone(), path, body).await
    }

    /// `POST /threads/{id}/act`: answers a bot's own card `item`.
    pub async fn act(&self, thread: String, item: u64, answer: CardAnswer) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/act")?;
        let answer = answer.into();
        unit_call(self.conn.clone(), path, Act { item, answer }).await
    }

    /// `POST /threads/{id}/retry`: sends the last message again after a turn that failed.
    pub async fn retry(&self, thread: String) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/retry")?;
        unit_call(self.conn.clone(), path, Empty {}).await
    }

    /// `POST /threads/{id}/read`: seen up to `item`.
    pub async fn mark_read(&self, thread: String, item: u64) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/read")?;
        unit_call(self.conn.clone(), path, ReadMark { item }).await
    }

    /// `POST /threads/{id}/model`: switches the thread's model and, when given, its effort (empty: default; `None` keeps the thread's saved effort); answers the note item.
    pub async fn pick_model(
        &self,
        thread: String,
        model: String,
        effort: Option<String>,
    ) -> Result<ChatItem, FfiError> {
        let conn = self.conn.clone();
        let path = thread_path(&thread, "/model")?;
        let body = ModelPick { model, effort };
        runtime::run(async move {
            let item: Item = conn.post(&path, &body).await?.ok()?.decode()?;
            ChatItem::new(&item)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thread_id_must_be_one_safe_segment() {
        assert_eq!(
            thread_path("t-1_a", "/send").unwrap(),
            "/threads/t-1_a/send"
        );
        for bad in ["", "..", "a/b", "a?b", "a b"] {
            assert!(thread_path(bad, "").is_err(), "{bad}");
        }
        assert!(message("hi".into(), String::new(), vec![]).is_err());
        let sent = vec![Attachment {
            name: "a.txt".into(),
            data: b"hi".to_vec(),
        }];
        let m = message("hi".into(), "r".into(), sent).unwrap();
        assert_eq!(
            (m.files[0].name.as_str(), m.files[0].data.as_str()),
            ("a.txt", "aGk=")
        );
    }
}
