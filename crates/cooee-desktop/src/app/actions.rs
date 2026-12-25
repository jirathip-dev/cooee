use cooee_ffi::models::Server;
use cooee_proto::api::{Home, Slice};
use gpui::Context;
use serde::de::IgnoredAny;

use crate::app::{Desk, now_ms};
use crate::features::chat::state::Chat;
use crate::features::home::state::Sidebar;
use crate::shared::link::{Link, segment};

impl Desk {
    pub(crate) fn open_link(&mut self, saved: Server, cx: &mut Context<Self>) {
        self.reset_search();
        if let Some(old) = self.link.as_mut() {
            old.stop();
        }
        self.guard.reset();
        self.home_problem = None;
        self.portrait = crate::app::portrait::Portrait::default();
        self.birds.reset_header();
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

    pub(crate) fn disconnect(&mut self) {
        self.reset_search();
        if let Some(mut link) = self.link.take() {
            link.stop();
        }
        self.guard.reset();
        self.home_problem = None;
        self.portrait = crate::app::portrait::Portrait::default();
        self.birds.reset_header();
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

    pub(crate) fn call<T: 'static>(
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

    pub(crate) fn call_handled<T: 'static>(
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

    pub(crate) fn reload_home(&mut self, cx: &mut Context<Self>) {
        let ticket = self.guard.begin_home();
        self.call_handled(
            cx,
            async |c| c.get_typed::<Home>("/home").await,
            move |desk, home, _| {
                if !desk.guard.accept_home(ticket) {
                    return;
                }
                desk.sidebar = Sidebar::new(&home, now_ms());
                desk.check_scope();
                desk.home = Some(home);
                desk.home_problem = None;
            },
            move |desk, e, _| {
                if desk.guard.accept_home(ticket) {
                    desk.home_problem = Some(e.to_string());
                }
            },
        );
    }

    pub(crate) fn new_chat(&mut self) {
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

    pub(crate) fn new_chat_for(&mut self, persona: Option<String>) {
        self.compose_new(persona.as_deref());
        self.guard.begin_new_chat();
        self.portrait = crate::app::portrait::Portrait::default();
        self.birds.reset_header();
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

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.leave_search();
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        self.begin_portrait(&id);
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
                desk.portrait.opening = None;
                let row = desk.sidebar.rows.iter().find(|r| r.thread == id);
                let (title, name) =
                    row.map_or((id.as_str(), ""), |r| (r.title.as_str(), r.name.as_str()));
                let bird = row.map_or_else(|| cooee_birds::BirdLook::of(None, &id), |r| r.bird);
                let mut chat = Chat::new(&id, (title, name), bird, slice);
                desk.compose_in(&id);
                if let Some(link) = desk.link.as_mut()
                    && let Err(e) = link.watch(&id, &chat.cursor)
                {
                    desk.error = Some(e.to_string());
                }
                let mark = desk
                    .search
                    .visit
                    .is_none()
                    .then(|| chat.take_read_mark())
                    .flatten();
                desk.voice.set_thread(Some(id.clone()), chat.queues());
                desk.chat = Some(chat);
                desk.update_portrait();
                desk.scroll.scroll_to_bottom();
                if let Some(item) = mark {
                    desk.mark_read(&id, item, cx);
                }
            },
            move |desk, e, _| {
                if desk.guard.is_current_open(ticket)
                    && let Some(wait) = &mut desk.portrait.opening
                {
                    wait.failed = Some(e.to_string());
                }
            },
        );
    }

    pub(crate) fn load_older(&mut self, cx: &mut Context<Self>) {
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

    pub(crate) fn mark_read(&self, id: &str, item: u64, cx: &mut Context<Self>) {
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
}
