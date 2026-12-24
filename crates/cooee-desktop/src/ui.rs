mod actions;
mod birds;
mod cards;
mod chat;
mod chat_search;
mod composer;
mod connect;
mod jobs;
mod link;
mod markdown;
mod portrait;
mod profile;
mod settings;
mod sidebar;
mod style;
mod update;
mod voice;

use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cooee_ffi::StreamEvent;
use cooee_ffi::models::ModelOffer;
use cooee_proto::Item;
use cooee_proto::api::{Home, codec};
use gpui::{
    App, Bounds, Context, FocusHandle, IntoElement, ParentElement, Render, ScrollHandle, Styled,
    TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions, div, prelude::*, px,
    size,
};

use crate::model::chat::{Chat, Effect};
use crate::model::composer::Composer;
use crate::model::guard::NavGuard;
use crate::model::server;
use crate::model::sidebar::Sidebar;
use crate::model::theme::Palette;
use crate::model::updater::{
    acknowledge_startup_if_pending, recover_interrupted_swaps, running_app_bundle_path,
};
use birds::Birds;
use link::{Heard, Link};

const FRAME: Duration = Duration::from_millis(33);

/// Opens the window and runs until it closes.
pub fn run() {
    if let Some(bundle) = running_app_bundle_path() {
        drop(acknowledge_startup_if_pending(&bundle));
        drop(recover_interrupted_swaps(&bundle));
    }
    gpui_platform::application().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Cooee".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| cx.new(|cx| Desk::new(window, cx)))
            .detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

/// The window's state.
pub struct Desk {
    palette: Palette,
    preferred_dark: Option<bool>,
    link: Option<Link>,
    home: Option<Home>,
    sidebar: Sidebar,
    search: chat_search::Search,
    chat: Option<Chat>,
    new_chat: Option<String>,
    guard: NavGuard,
    loading_older: bool,
    composer: Composer,
    composer_menu: bool,
    model_picker: Option<Vec<ModelOffer>>,
    secrets: HashMap<(String, u64), String>,
    active_secret: Option<(String, u64)>,
    settings: settings::SettingsState,
    updater: update::UpdaterUi,
    voice: voice::VoiceUi,
    focus: FocusHandle,
    scroll: ScrollHandle,
    draft_scroll: ScrollHandle,
    birds: Birds,
    portrait: portrait::Portrait,
    home_problem: Option<String>,
    connect: connect::Form,
    error: Option<String>,
    offline: bool,
    started: Instant,
}

pub(super) fn now_ms() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

fn window_dark(window: &Window) -> bool {
    matches!(
        window.appearance(),
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

impl Desk {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_appearance(window, |this, window, cx| {
            this.palette = Palette::of(this.preferred_dark.unwrap_or(window_dark(window)));
            cx.notify();
        })
        .detach();
        let preferred_dark = Palette::preference(&server::folder());
        let mut desk = Self {
            palette: Palette::of(preferred_dark.unwrap_or(window_dark(window))),
            preferred_dark,
            link: None,
            home: None,
            sidebar: Sidebar::default(),
            search: chat_search::Search::default(),
            chat: None,
            new_chat: None,
            guard: NavGuard::default(),
            loading_older: false,
            composer: Composer::default(),
            composer_menu: false,
            model_picker: None,
            secrets: HashMap::new(),
            active_secret: None,
            settings: settings::SettingsState::default(),
            updater: update::UpdaterUi::default(),
            voice: voice::VoiceUi::default(),
            focus,
            scroll: ScrollHandle::new(),
            draft_scroll: ScrollHandle::new(),
            birds: Birds::start(),
            portrait: portrait::Portrait::default(),
            home_problem: None,
            connect: connect::Form::default(),
            error: None,
            offline: false,
            started: Instant::now(),
        };
        desk.maybe_startup_update_check();
        match server::load(&server::folder()) {
            Ok(Some(saved)) => desk.open_link(saved, cx),
            Ok(None) => {}
            Err(e) => desk.error = Some(format!("Couldn't read the saved server: {e}")),
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(FRAME).await;
                if this.update(cx, Desk::tick).is_err() {
                    break;
                }
            }
        })
        .detach();
        desk
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = self.voice.poll_speaker();
        changed |= self.updater.poll();
        if self.updater.take_should_quit() {
            cx.quit();
            return;
        }
        self.press_tick();
        let heard: Vec<Heard> = self
            .link
            .as_ref()
            .map_or_default(|l| l.heard.try_iter().collect());
        for h in heard {
            changed = true;
            self.hear(h, cx);
        }
        changed |= self.poll_search(cx);
        let mut jobs = self.bird_jobs();
        self.context_bird(&mut jobs);
        let secs = self.started.elapsed().as_secs_f32();
        changed |= self
            .birds
            .tick(jobs, secs, self.palette.dark, cx.reduce_motion());
        if changed {
            cx.notify();
        }
    }

    fn hear(&mut self, heard: Heard, cx: &mut Context<Self>) {
        match heard {
            Heard::Event(id, event) => {
                let decoded_item = match event.as_ref() {
                    StreamEvent::Item { item } => {
                        codec::decode::<Item>(item.encoded.as_bytes()).ok()
                    }
                    _ => None,
                };
                let at_end = self.following();
                let (effect, mark, queues) = {
                    let Some(chat) = self.chat.as_mut().filter(|c| c.thread == id) else {
                        return;
                    };
                    let effect = chat.apply(*event);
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
                    self.scroll.scroll_to_bottom();
                }
            }
            Heard::Home => self.reload_home(cx),
            Heard::Connection(state) => {
                self.offline = state != cooee_ffi::models::ConnectionState::Live;
            }
            Heard::End(Some(e)) => self.error = Some(e.to_string()),
            Heard::End(None) => {}
        }
    }
}

impl Render for Desk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.birds.release(window);
        let p = self.palette;
        let root = div()
            .id("desk")
            .size_full()
            .flex()
            .bg(style::color(p.background))
            .text_color(style::color(p.foreground))
            .font_family(style::FONT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key));
        if self.link.is_none() {
            return root.child(self.connect_view(cx));
        }
        let main = if self.settings.open {
            self.settings_view(cx)
        } else if let Some(visit) = &self.search.visit {
            self.history_reader(visit, cx)
        } else {
            self.chat_view(cx)
        };
        let shown = self.portrait.profile && !self.settings.open && self.chat.is_some();
        let wide = window.viewport_size().width >= px(1050.);
        root.relative()
            .child(self.sidebar_view(cx))
            .child(main)
            .children(shown.then(|| self.profile_view(wide, cx)))
    }
}
