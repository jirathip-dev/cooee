use cooee_proto::agents::Agent;
use cooee_proto::api::{Archive, Mute, Reaction, ReadMark, Slice, Title};
use serde::de::IgnoredAny;

use super::threads::thread_path;
use super::{CooeeClient, safe_path};
use crate::FfiError;

const FOREVER: u64 = 253_402_300_799_000;

/// What the owner can do to a chat from its menu.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ChatMove {
    Read,
    Unread,
    Pin { on: bool },
    Mute { on: bool },
    Rename { name: String },
    Hide,
}

#[uniffi::export]
impl CooeeClient {
    /// Makes `what` on a chat, or on its `bot`: a bot is what's pinned, and its chat carries its name.
    pub async fn move_chat(
        &self,
        thread: String,
        bot: Option<String>,
        what: ChatMove,
    ) -> Result<(), FfiError> {
        let at = |route: &str| thread_path(&thread, route);
        match (what, bot) {
            (ChatMove::Read, _) => {
                let slice: Slice = self.get_typed(&at("/messages")?).await?;
                let item = slice.items.last().map_or(0, |i| i.id);
                self.tell(at("/read")?, ReadMark { item }).await
            }
            (ChatMove::Unread, _) => self.tell(at("/unread")?, ()).await,
            (ChatMove::Pin { on }, Some(bot)) => {
                self.edit_bot(&bot, |a| a.pinned = on).await?;
                Ok(())
            }
            (ChatMove::Pin { .. }, None) => Ok(()),
            (ChatMove::Mute { on }, _) => {
                let until = if on { FOREVER } else { 0 };
                self.tell(at("/mute")?, Mute { until }).await
            }
            (ChatMove::Rename { name }, Some(bot)) => {
                self.edit_bot(&bot, |a| a.name = name).await?;
                Ok(())
            }
            (ChatMove::Rename { name }, None) => {
                self.tell(at("/title")?, Title { title: name }).await
            }
            (ChatMove::Hide, _) => self.tell(at("/archive")?, Archive { on: true }).await,
        }
    }

    /// `POST /threads/{id}/react`: gives `emoji` to item `item`, or takes it back.
    pub async fn react(
        &self,
        thread: String,
        item: u64,
        emoji: String,
        on: bool,
    ) -> Result<(), FfiError> {
        let path = thread_path(&thread, "/react")?;
        self.tell(path, Reaction { item, emoji, on }).await
    }
}

impl CooeeClient {
    pub(super) async fn tell<B>(&self, path: String, body: B) -> Result<(), FfiError>
    where
        B: serde::Serialize + Send + Sync + 'static,
    {
        self.post_typed::<_, IgnoredAny>(&path, body).await?;
        Ok(())
    }

    pub(super) async fn edit_bot(
        &self,
        bot: &str,
        change: impl FnOnce(&mut Agent) + Send,
    ) -> Result<Agent, FfiError> {
        let path = safe_path("/personas", bot, "")?;
        let mut agent: Agent = self.get_typed(&path).await?;
        change(&mut agent);
        self.put_typed(&path, agent).await
    }
}
