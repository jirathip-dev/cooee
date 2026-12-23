//! The GPUI window (macOS): the sessions sidebar beside the open chat (`docs/design/v1`'s `sessions-1440-*` and
//! `chat-1440-*`), or the pairing screen until this Mac is paired with a cooee.

mod actions;
mod birds;
mod cards;
mod chat;
mod composer;
mod connect;
mod link;
mod markdown;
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

/// How often the window takes its streams' events and the birds' frames: 30 a second.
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
    link: Option<Link>,
    home: Option<Home>,
    sidebar: Sidebar,
    chat: Option<Chat>,
    /// The persona a new chat (`+`) starts with, while one is being written.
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
    birds: Birds,
    connect: connect::Form,
    error: Option<String>,
    offline: bool,
    started: Instant,
}

/// Unix milliseconds now.
pub(super) fn now_ms() -> u64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}

impl Desk {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        cx.observe_window_appearance(window, |this, window, cx| {
            let dark = matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            );
            this.palette = Palette::of(dark);
            cx.notify();
        })
        .detach();
        let mut desk = Self {
            palette: Palette::of(dark),
            link: None,
            home: None,
            sidebar: Sidebar::default(),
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
            birds: Birds::start(),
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

    /// Takes what the streams heard and the birds drew, and asks for the next birds.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = self.voice.poll_speaker();
        changed |= self.updater.poll();
        if self.updater.take_should_quit() {
            cx.quit();
            return;
        }
        let heard: Vec<Heard> = self
            .link
            .as_ref()
            .map_or_default(|l| l.heard.try_iter().collect());
        for h in heard {
            changed = true;
            self.hear(h, cx);
        }
        let jobs = self.bird_jobs();
        let secs = self.started.elapsed().as_secs_f32();
        changed |= self.birds.tick(jobs, secs, self.palette.dark);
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
                let (effect, mark, queues, at_end) = {
                    let Some(chat) = self.chat.as_mut().filter(|c| c.thread == id) else {
                        return;
                    };
                    let at_end = self.scroll.offset().y <= px(48.) - self.scroll.max_offset().y;
                    let effect = chat.apply(*event);
                    let mark = (effect != Effect::Reload)
                        .then(|| chat.take_read_mark())
                        .flatten();
                    (effect, mark, chat.queues(), at_end)
                };
                self.voice.set_working(queues);
                if let Some(item) = decoded_item {
                    self.voice_on_item(item, cx);
                }
                match effect {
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
        } else {
            self.chat_view(cx)
        };
        root.child(self.sidebar_view(cx)).child(main)
    }
}
