use cooee_proto::api::{Created, File, Message, ModelPick, QueuedRef, Start, Tag};
use gpui::Context;
use serde::de::IgnoredAny;

use crate::app::Desk;
use crate::features::chat::draft::AttachedFile;
use crate::features::search::Draft;
use crate::shared::link::{random_id, segment};

impl Desk {
    pub(crate) fn send(&mut self, text: String, files: Vec<AttachedFile>, cx: &mut Context<Self>) {
        let rid = random_id();
        if let Some(persona) = self.chat.new.clone() {
            return self.start(persona, text, files, rid, cx);
        }
        let group = self.open_group().is_some();
        let Some(chat) = self.chat.open.as_mut() else {
            return;
        };
        let encoded: Vec<File> = files
            .iter()
            .map(|f| File::from_bytes(f.name.clone(), &f.data))
            .collect();
        chat.sending(&rid, &text);
        let thread = chat.thread.clone();
        let (failed, unsent) = (thread.clone(), (rid.clone(), text.clone()));
        let route = if chat.queues() && !group {
            "queue"
        } else {
            "send"
        };
        let path = format!("/threads/{}/{route}", segment(&thread));
        let message = Message {
            text,
            random_id: Tag(rid.clone()),
            files: encoded,
            via: None,
        };
        self.chat.scroll.scroll_to_bottom();
        self.call_handled(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, message).await,
            move |desk, _, _| {
                if route == "queue"
                    && let Some(chat) = desk.chat.showing(&thread)
                {
                    chat.sent(&rid);
                }
            },
            move |desk, e, _| {
                let (rid, text) = unsent;
                if let Some(chat) = desk.chat.showing(&failed) {
                    chat.sent(&rid);
                }
                desk.give_back(Draft::Thread(failed), &text, files);
                desk.error = Some(format!("Your message wasn’t sent. {e}"));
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
            .data
            .as_ref()
            .and_then(|h| h.personas.iter().find(|p| p.persona.id == persona))
            .map_or_default(|p| p.persona.agent.clone());
        let encoded: Vec<File> = files
            .iter()
            .map(|f| File::from_bytes(f.name.clone(), &f.data))
            .collect();
        let (to, unsent) = (Draft::New(persona.clone()), text.clone());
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
                desk.give_back(to, &unsent, files);
                desk.error = Some(format!("Your message wasn’t sent. {e}"));
            },
        );
    }

    pub(crate) fn post<B: serde::Serialize + Send + Sync + 'static>(
        &mut self,
        route: &str,
        body: B,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chat.open.as_ref() else {
            return;
        };
        let path = format!("/threads/{}/{route}", segment(&chat.thread));
        self.call(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, body).await,
            |_, _, _| {},
        );
    }

    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) {
        self.portrait.stop();
        self.post("cancel", (), cx);
    }

    pub(crate) fn pick_model(&mut self, model: String, cx: &mut Context<Self>) {
        self.chat.composer.models = None;
        self.post(
            "model",
            ModelPick {
                model,
                effort: None,
            },
            cx,
        );
    }

    pub(crate) fn open_model_picker(&mut self, cx: &mut Context<Self>) {
        self.chat.composer.menu = false;
        self.call(
            cx,
            async |c| c.models().await,
            |desk, offers, _| {
                desk.chat.composer.models = Some(offers);
                desk.error = None;
            },
        );
    }

    pub(crate) fn requeue(&mut self, random_id: String, now: bool, cx: &mut Context<Self>) {
        self.post(
            if now { "steer" } else { "unqueue" },
            QueuedRef { random_id },
            cx,
        );
    }
}
