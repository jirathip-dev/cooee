//! Turn actions: sending or queueing messages with attachments, starting new chats, stopping turns,
//! picking models (`/model`), and queue actions (`send now` / `remove`).

use cooee_core::Via;
use cooee_core::api::{Created, File, Message, ModelPick, QueuedRef, Start, Tag};
use gpui::Context;
use serde::de::IgnoredAny;

use super::super::Desk;
use super::super::link::{random_id, segment};
use crate::model::composer::AttachedFile;

impl Desk {
    /// Sends `text` and `files` to the open chat (queued behind a working turn), or starts the new chat.
    pub(in crate::ui) fn send(
        &mut self,
        text: String,
        files: Vec<AttachedFile>,
        via: Option<Via>,
        cx: &mut Context<Self>,
    ) {
        let rid = random_id();
        if let Some(persona) = self.new_chat.clone() {
            return self.start(persona, text, files, rid, cx);
        }
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        let encoded: Vec<File> = files
            .iter()
            .map(|f| File::from_bytes(f.name.clone(), &f.data))
            .collect();
        chat.sending(&rid, &text);
        let thread = chat.thread.clone();
        let route = if chat.queues() { "queue" } else { "send" };
        let path = format!("/threads/{}/{route}", segment(&thread));
        let message = Message {
            text,
            random_id: Tag(rid.clone()),
            files: encoded,
            via,
        };
        self.scroll.scroll_to_bottom();
        self.call(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, message).await,
            move |desk, _, _| {
                if route == "queue"
                    && let Some(chat) = desk.chat.as_mut().filter(|c| c.thread == thread)
                {
                    chat.sent(&rid);
                }
            },
        );
    }

    fn start(
        &mut self,
        persona: String,
        text: String,
        files: Vec<AttachedFile>,
        rid: String,
        cx: &mut Context<Self>,
    ) {
        let agent = self
            .home
            .as_ref()
            .and_then(|h| h.personas.iter().find(|p| p.persona.id == persona))
            .map_or_default(|p| p.persona.agent.clone());
        let encoded: Vec<File> = files
            .iter()
            .map(|f| File::from_bytes(f.name.clone(), &f.data))
            .collect();
        let restore_text = text.clone();
        let ticket = self.guard.open_ticket();
        let start = Start {
            agent,
            folder: std::path::PathBuf::new(),
            text,
            random_id: Tag(rid),
            account: None,
            background: false,
            profile: Some(persona),
            model: String::new(),
            effort: String::new(),
            setup: false,
            files: encoded,
        };
        self.call_handled(
            cx,
            async move |c| c.post_typed::<_, Created>("/threads", start).await,
            move |desk, made, cx| {
                desk.reload_home(cx);
                if desk.guard.is_current_open(ticket) {
                    desk.open(made.id, cx);
                }
            },
            move |desk, e, _| {
                if desk.guard.is_current_open(ticket) {
                    desk.composer.restore_if_empty(&restore_text, files);
                }
                desk.error = Some(e.to_string());
            },
        );
    }

    /// A post to the open chat's `route` with `body`, its answer ignored (the stream shows what changed).
    pub(in crate::ui) fn post<B: serde::Serialize + Send + Sync + 'static>(
        &mut self,
        route: &str,
        body: B,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat.as_ref() else {
            return;
        };
        let path = format!("/threads/{}/{route}", segment(&chat.thread));
        self.call(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, body).await,
            |_, _, _| {},
        );
    }

    pub(in crate::ui) fn stop(&mut self, cx: &mut Context<Self>) {
        self.post("cancel", (), cx);
    }

    /// Picks `model` for the open chat (`POST /threads/{id}/model`; empty resets to agent default).
    pub(in crate::ui) fn pick_model(&mut self, model: String, cx: &mut Context<Self>) {
        self.model_picker = None;
        self.post(
            "model",
            ModelPick {
                model,
                effort: String::new(),
            },
            cx,
        );
    }

    /// Opens the inline model picker populated from `GET /models`.
    pub(in crate::ui) fn open_model_picker(&mut self, cx: &mut Context<Self>) {
        self.composer_menu = false;
        self.call(
            cx,
            async |c| c.models().await,
            |desk, offers, _| {
                desk.model_picker = Some(offers);
                desk.error = None;
            },
        );
    }

    /// The queue's **send now** (`steer`) or **remove** (`unqueue`).
    pub(in crate::ui) fn requeue(&mut self, random_id: String, now: bool, cx: &mut Context<Self>) {
        self.post(
            if now { "steer" } else { "unqueue" },
            QueuedRef { random_id },
            cx,
        );
    }
}
