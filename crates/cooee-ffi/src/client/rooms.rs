use cooee_proto::api::{Created, NewRoom, Seat};

use super::CooeeClient;
use super::threads::thread_path;
use crate::FfiError;

#[uniffi::export]
impl CooeeClient {
    /// `POST /rooms`: a new group of the bots `members` (an empty `title`: their names), keyed `random_id`; answers its chat's id.
    pub async fn create_group(
        &self,
        title: String,
        members: Vec<String>,
        random_id: String,
    ) -> Result<String, FfiError> {
        let new = NewRoom {
            title,
            members,
            random_id,
        };
        let made: Created = self.post_typed("/rooms", new).await?;
        Ok(made.id)
    }

    /// `POST /threads/{id}/members`: puts `bot` in the group at place `at` (none: last), or moves it there.
    pub async fn seat_bot(
        &self,
        thread: String,
        bot: String,
        at: Option<u32>,
    ) -> Result<(), FfiError> {
        let seat = Seat {
            persona: bot,
            remove: false,
            at: at.and_then(|n| usize::try_from(n).ok()),
        };
        self.tell(thread_path(&thread, "/members")?, seat).await
    }

    /// `POST /threads/{id}/members`: takes `bot` out of the group.
    pub async fn unseat_bot(&self, thread: String, bot: String) -> Result<(), FfiError> {
        let seat = Seat {
            persona: bot,
            remove: true,
            at: None,
        };
        self.tell(thread_path(&thread, "/members")?, seat).await
    }
}
