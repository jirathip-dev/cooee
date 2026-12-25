use cooee_ffi::StreamEvent;
use cooee_proto::Item;
use cooee_proto::api::{ReadMark, Slice, codec};
use gpui::Context;
use serde::de::IgnoredAny;

use crate::app::Desk;
use crate::features::chat::state::{Chat, Effect};
use crate::shared::link::segment;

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
        self.voice.set_thread(None, false);
        self.chat.open = None;
        self.chat.loading_older = false;
        self.settings.open = false;
        self.chat.close_menus();
        self.chat.new = persona;
    }

    pub(crate) fn open(&mut self, id: String, cx: &mut Context<Self>) {
        self.leave_search();
        if let Some(link) = self.link.as_mut() {
            link.unwatch();
        }
        self.begin_portrait(&id);
        let ticket = self.guard.begin_open(&id);
        let path = format!("/threads/{}/messages", segment(&id));
        self.chat.new = None;
        self.chat.loading_older = false;
        self.settings.open = false;
        self.chat.close_menus();
        self.call_handled(
            cx,
            async move |c| c.get_typed::<Slice>(&path).await,
            move |desk, slice, cx| {
                if !desk.guard.accept_open(ticket, &id) {
                    return;
                }
                desk.portrait.opening = None;
                let row = desk.home.row(&id);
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
                desk.chat.open = Some(chat);
                desk.update_portrait();
                desk.chat.scroll.scroll_to_bottom();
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
                if let Some(chat) = desk.chat.showing(&id) {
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

    pub(crate) fn hear_chat(&mut self, id: String, event: StreamEvent, cx: &mut Context<Self>) {
        let decoded_item = match &event {
            StreamEvent::Item { item } => codec::decode::<Item>(item.encoded.as_bytes()).ok(),
            _ => None,
        };
        let at_end = self.following();
        let (effect, mark, queues) = {
            let Some(chat) = self.chat.showing(&id) else {
                return;
            };
            let effect = chat.apply(event);
            let mark = (self.search.visit.is_none() && effect != Effect::Reload)
                .then(|| chat.take_read_mark())
                .flatten();
            (effect, mark, chat.queues())
        };
        self.update_portrait();
        self.voice.set_working(queues);
        if let Some(item) = decoded_item {
            self.voice_on_item(item, cx);
        }
        match effect {
            Effect::Reload if self.search.visit.is_some() => self.search.reload = true,
            Effect::Reload => self.open(id, cx),
            Effect::Home => {
                self.reload_home(cx);
                if let Some(item) = mark {
                    self.mark_read(&id, item, cx);
                }
            }
            Effect::None => {
                if let Some(item) = mark {
                    self.mark_read(&id, item, cx);
                }
            }
        }
        if at_end {
            self.chat.scroll.scroll_to_bottom();
        }
    }
}
