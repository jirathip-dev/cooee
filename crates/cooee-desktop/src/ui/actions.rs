//! What the window asks its server: connection lifecycle, Home refreshes, opening chats (with stale-response
//! guards), loading older history pages, read marks, and per-frame bird render jobs.

pub(super) mod approve;
mod turns;

use cooee_ffi::models::Server;
use cooee_proto::api::{Home, Slice};
use gpui::Context;
use serde::de::IgnoredAny;

use super::birds::Job;
use super::link::{Link, segment};
use super::{Desk, now_ms};
use crate::model::chat::Chat;
use crate::model::sidebar::Sidebar;

/// The header bird's side in pixels (88 pt at 2×), and the sidebar's pinned (76 pt) and row birds.
const HEADER: u32 = 176;
const PINNED: u32 = 152;
const ROW: u32 = 80;

impl Desk {
    pub(super) fn open_link(&mut self, saved: Server, cx: &mut Context<Self>) {
        if let Some(old) = self.link.as_mut() {
            old.stop();
        }
        self.guard.reset();
        self.chat = None;
        self.new_chat = None;
        self.loading_older = false;
        self.settings.open = false;
        match Link::new(saved) {
            Ok(mut link) => {
                if let Err(e) = link.watch_home() {
                    self.error = Some(e.to_string());
                }
                self.link = Some(link);
                self.reload_home(cx);
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    pub(super) fn disconnect(&mut self) {
        if let Some(mut link) = self.link.take() {
            link.stop();
        }
        self.guard.reset();
        self.voice.end_call();
        self.home = None;
        self.sidebar = Sidebar::default();
        self.chat = None;
        self.new_chat = None;
        self.loading_older = false;
        self.settings.open = false;
        self.model_picker = None;
        self.composer_menu = false;
        self.secrets.clear();
        self.active_secret = None;
        self.error = None;
    }

    /// Runs `call` with the client and hands its answer to `then` on the window.
    pub(super) fn call<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(
            std::sync::Arc<cooee_ffi::client::CooeeClient>,
        ) -> Result<T, cooee_ffi::FfiError>
        + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.call_handled(cx, call, then, |desk, e, _| {
            desk.error = Some(e.to_string());
        });
    }

    pub(super) fn call_handled<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        call: impl AsyncFnOnce(
            std::sync::Arc<cooee_ffi::client::CooeeClient>,
        ) -> Result<T, cooee_ffi::FfiError>
        + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        on_err: impl FnOnce(&mut Self, cooee_ffi::FfiError, &mut Context<Self>) + 'static,
    ) {
        let Some(client) = self.link.as_ref().map(|l| l.client.clone()) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let answer = call(client).await;
            this.update(cx, |desk, cx| {
                match answer {
                    Ok(v) => then(desk, v, cx),
                    Err(e) => on_err(desk, e, cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn reload_home(&mut self, cx: &mut Context<Self>) {
        let ticket = self.guard.begin_home();
        self.call_handled(
            cx,
            async |c| c.get_typed::<Home>("/home").await,
            move |desk, home, _| {
                if !desk.guard.accept_home(ticket) {
                    return;
                }
                desk.sidebar = Sidebar::new(&home, now_ms());
                desk.home = Some(home);
                desk.error = None;
            },
            move |desk, e, _| {
                if desk.guard.accept_home(ticket) {
                    desk.error = Some(e.to_string());
                }
            },
        );
    }

    /// Starts a new chat with the default persona, cancelling any in-flight chat open.
    pub(super) fn new_chat(&mut self) {
        let persona = self
            .sidebar
            .pinned
            .first()
            .map(|p| p.id.clone())
            .or_else(|| {
                self.home
                    .as_ref()
                    .and_then(|h| h.personas.first())
                    .map(|p| p.persona.id.clone())
            });
        self.new_chat_for(persona);
    }

    /// Starts a new chat with `persona`, cancelling any in-flight chat open.
    pub(super) fn new_chat_for(&mut self, persona: Option<String>) {
        self.guard.begin_new_chat();
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        self.voice.set_thread(None, false);
        self.chat = None;
        self.loading_older = false;
        self.settings.open = false;
        self.model_picker = None;
        self.composer_menu = false;
        self.active_secret = None;
        self.new_chat = persona;
    }

    /// Opens chat `id`: its newest page, then its stream from the page's cursor.
    /// Stale responses from superseded chat switches are ignored.
    pub(super) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        let ticket = self.guard.begin_open(&id);
        let path = format!("/threads/{}/messages", segment(&id));
        self.new_chat = None;
        self.loading_older = false;
        self.settings.open = false;
        self.model_picker = None;
        self.composer_menu = false;
        self.active_secret = None;
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, cx| {
                if !desk.guard.accept_open(ticket, &id) {
                    return;
                }
                let row = desk.sidebar.rows.iter().find(|r| r.thread == id);
                let (title, name) =
                    row.map_or((id.as_str(), ""), |r| (r.title.as_str(), r.name.as_str()));
                let bird = row.map_or_else(|| cooee_birds::BirdLook::of(None, &id), |r| r.bird);
                let mut chat = Chat::new(&id, (title, name), bird, slice);
                if let Some(link) = desk.link.as_mut()
                    && let Err(e) = link.watch(&id, &chat.cursor)
                {
                    desk.error = Some(e.to_string());
                }
                let mark = chat.take_read_mark();
                desk.voice.set_thread(Some(id.clone()), chat.queues());
                desk.chat = Some(chat);
                desk.scroll.scroll_to_bottom();
                if let Some(item) = mark {
                    desk.mark_read(&id, item, cx);
                }
            },
            move |desk, e, _| {
                if desk.guard.is_current_open(ticket) {
                    desk.error = Some(e.to_string());
                }
            },
        );
    }

    /// Loads the previous 50 items before the earliest loaded item in the open chat.
    pub(super) fn load_older(&mut self, cx: &mut Context<Self>) {
        if self.loading_older {
            return;
        }
        let Some(chat) = self.chat.as_ref() else {
            return;
        };
        let Some(oldest) = chat.oldest_id().filter(|_| chat.has_older()) else {
            return;
        };
        let id = chat.thread.clone();
        let err_id = id.clone();
        let ticket = self.guard.open_ticket();
        let path = format!(
            "/threads/{}/messages?around={oldest}&before=50&after=0",
            segment(&id)
        );
        self.loading_older = true;
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, _| {
                if !desk.guard.accept_older(ticket, &id) {
                    return;
                }
                desk.loading_older = false;
                if let Some(chat) = desk.chat.as_mut().filter(|c| c.thread == id) {
                    chat.prepend_older(slice);
                }
            },
            move |desk, e, _| {
                if desk.guard.accept_older(ticket, &err_id) {
                    desk.loading_older = false;
                    desk.error = Some(e.to_string());
                }
            },
        );
    }

    pub(super) fn mark_read(&self, id: &str, item: u64, cx: &mut Context<Self>) {
        let thread = id.to_owned();
        let path = format!("/threads/{}/read", segment(id));
        let body = cooee_proto::api::ReadMark { item };
        let retry_thread = thread.clone();
        self.call_handled(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, body).await,
            move |desk, _, cx| {
                if let Some(chat) = desk.chat.as_mut().filter(|c| c.thread == thread) {
                    chat.confirm_read_mark(item);
                }
                desk.reload_home(cx);
            },
            move |desk, _, _| {
                if let Some(chat) = desk.chat.as_mut().filter(|c| c.thread == retry_thread) {
                    chat.retry_read_mark();
                }
            },
        );
    }

    /// The birds to draw this frame: the open chat's header bird every frame, the sidebar's with it.
    pub(super) fn bird_jobs(&self) -> Vec<Job> {
        let mut jobs = Vec::new();
        if let Some(chat) = &self.chat {
            jobs.push(Job {
                key: "header".into(),
                look: chat.bird,
                mood: chat.mood(),
                side: HEADER,
            });
        }
        for p in &self.sidebar.pinned {
            jobs.push(Job {
                key: format!("pin:{}", p.id),
                look: p.bird,
                mood: p.lane.mood(),
                side: PINNED,
            });
        }
        for r in &self.sidebar.rows {
            jobs.push(Job {
                key: format!("row:{}", r.thread),
                look: r.bird,
                mood: r.lane.mood(),
                side: ROW,
            });
        }
        jobs
    }
}
