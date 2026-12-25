use cooee_ffi::StreamEvent;
use cooee_proto::api::{ReadMark, Slice};
use gpui::Context;
use serde::de::IgnoredAny;

use crate::app::Desk;
use crate::features::chat::pane::Reload;
use crate::features::chat::state::{Chat, Effect};
use crate::features::chat::turns::about_a_message;
use crate::shared::link::segment;

fn newest_page(id: &str) -> String {
    format!("/threads/{}/messages", segment(id))
}

impl Desk {
    pub(crate) fn new_chat(&mut self) {
        self.new_chat_for(self.home.first_bot());
    }

    pub(crate) fn new_chat_for(&mut self, persona: Option<String>) {
        self.compose_new(persona.as_deref());
        self.guard.begin_new_chat();
        self.portrait = crate::app::portrait::Portrait::default();
        self.birds.reset_header();
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        self.chat.open = None;
        self.files.open = None;
        self.chat.loading_older = false;
        self.chat.reload = Reload::Settled;
        self.settings.open = false;
        self.chat.close_menus();
        self.chat.new = persona;
    }

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        let was_found = self.visited().is_some();
        self.leave_search();
        self.settings.open = false;
        self.chat.close_menus();
        self.compose_in(&id);
        if was_found {
            self.chat.scroll.scroll_to_bottom();
        }
        if let Some(chat) = self.chat.showing(&id) {
            if let Some(item) = chat.newest() {
                self.mark_read(&id, item, cx);
            }
            return;
        }
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        self.begin_portrait(&id);
        let ticket = self.guard.begin_open(&id);
        let path = newest_page(&id);
        self.chat.new = None;
        self.chat.loading_older = false;
        self.chat.reload = Reload::Settled;
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, cx| {
                if desk.guard.accept_open(ticket, &id) {
                    desk.show(&id, slice, cx);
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

    fn show(&mut self, id: &str, slice: Slice, cx: &mut Context<Self>) {
        self.portrait.opening = None;
        self.files.open = None;
        let row = self.home.row(id);
        let (title, name) = row.map_or((id, ""), |r| (r.title.as_str(), r.name.as_str()));
        let bird = row.map_or_else(|| cooee_birds::BirdLook::of(None, id), |r| r.bird);
        self.chat.open = Some(Chat::new(id, (title, name), bird, slice));
        self.chat.scroll.scroll_to_bottom();
        self.follow_chat(id, cx);
    }

    fn drop_delivered(&mut self) {
        let settled = self.error.as_deref().is_some_and(about_a_message);
        if self.chat.drop_delivered() && settled {
            self.error = None;
        }
    }

    fn follow_chat(&mut self, id: &str, cx: &mut Context<Self>) {
        self.drop_delivered();
        let cursor = self.chat.showing(id).map(|c| c.cursor.clone());
        if let Some((link, cursor)) = self.link.as_mut().zip(cursor)
            && let Err(e) = link.watch(id, &cursor)
        {
            self.error = Some(e.to_string());
        }
        self.update_portrait();
        self.read_open(cx);
    }

    pub(crate) fn read_open(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.open.as_mut();
        let chat = chat.filter(|_| self.search.visit.is_none());
        let mark = chat.and_then(|c| Some((c.thread.clone(), c.take_read_mark()?)));
        if let Some((id, item)) = mark {
            self.mark_read(&id, item, cx);
        }
    }

    pub(crate) fn reload_chat(&mut self, cx: &mut Context<Self>) {
        let Some(chat) = self.chat.open.as_ref() else {
            return;
        };
        if self.chat.reload == Reload::Asked {
            return;
        }
        let (id, failed) = (chat.thread.clone(), chat.thread.clone());
        self.chat.reload = Reload::Asked;
        let ticket = self.guard.open_ticket();
        let path = newest_page(&id);
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, cx| {
                if !desk.guard.accept_open(ticket, &id) {
                    return;
                }
                desk.chat.reload = Reload::Settled;
                let at_end = desk.following();
                if let Some(chat) = desk.chat.showing(&id) {
                    chat.refresh(slice);
                }
                desk.follow_chat(&id, cx);
                if at_end {
                    desk.chat.scroll.scroll_to_bottom();
                }
                desk.follow_file(cx);
            },
            move |desk, e, _| {
                if desk.guard.accept_open(ticket, &failed) {
                    desk.chat.reload = Reload::Failed(e.to_string());
                }
            },
        );
    }

    pub(crate) fn load_older(&mut self, cx: &mut Context<Self>) {
        if self.chat.loading_older {
            return;
        }
        let Some(chat) = self.chat.open.as_ref() else {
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
        self.chat.loading_older = true;
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, _| {
                if !desk.guard.accept_older(ticket, &id) {
                    return;
                }
                desk.chat.loading_older = false;
                let chat = desk.chat.showing(&id);
                if let Some(chat) = chat.filter(|c| c.oldest_id() == Some(oldest)) {
                    chat.prepend_older(slice);
                }
            },
            move |desk, e, _| {
                if desk.guard.accept_older(ticket, &err_id) {
                    desk.chat.loading_older = false;
                    desk.error = Some(e.to_string());
                }
            },
        );
    }

    pub(crate) fn mark_read(&self, id: &str, item: u64, cx: &mut Context<Self>) {
        let thread = id.to_owned();
        let path = format!("/threads/{}/read", segment(id));
        let body = ReadMark { item };
        let retry_thread = thread.clone();
        self.call_handled(
            cx,
            async move |c| c.post_typed::<_, IgnoredAny>(&path, body).await,
            move |desk, _, cx| {
                if let Some(chat) = desk.chat.showing(&thread) {
                    chat.confirm_read_mark(item);
                }
                desk.reload_home(cx);
            },
            move |desk, _, _| {
                if let Some(chat) = desk.chat.showing(&retry_thread) {
                    chat.retry_read_mark();
                }
            },
        );
    }

    pub(crate) fn hear_chat(&mut self, id: &str, event: StreamEvent, cx: &mut Context<Self>) {
        let at_end = self.following();
        let Some(chat) = self.chat.showing(id) else {
            return;
        };
        let effect = chat.apply(event);
        self.drop_delivered();
        self.update_portrait();
        match effect {
            Effect::Reload => self.reload_chat(cx),
            Effect::Home => {
                self.reload_home(cx);
                self.read_open(cx);
            }
            Effect::None => self.read_open(cx),
        }
        if at_end {
            self.chat.scroll.scroll_to_bottom();
        }
        self.follow_file(cx);
    }
}
