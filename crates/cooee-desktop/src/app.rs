mod actions;
pub(crate) mod jobs;
mod markdown;
pub(crate) mod parts;
pub(crate) mod portrait;
pub(crate) mod sheet;

use cooee_proto::Clock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{
    App, Bounds, Context, FocusHandle, IntoElement, ParentElement, Render, Styled, TitlebarOptions,
    Window, WindowAppearance, WindowBounds, WindowOptions, div, point, prelude::*, px, size,
};

use crate::features::chat::pane::{ChatPane, Reload};
use crate::features::devices::connect;
use crate::features::files::{pane::FilesPane, ready};
use crate::features::groups::Groups;
use crate::features::home::pane::HomePane;
use crate::features::notifications::Notifications;
use crate::features::updates::updater::{
    acknowledge_startup_if_pending, recover_interrupted_swaps, running_app_bundle_path,
};
use crate::features::updates::view as update;
use crate::features::{search, settings};
use crate::shared::birds::Birds;
use crate::shared::clock::read_offset;
use crate::shared::guard::NavGuard;
use crate::shared::icons::Icons;
use crate::shared::link::{Heard, Link};
use crate::shared::server;
use crate::shared::style;
use crate::shared::theme::Palette;

const FRAME: Duration = Duration::from_millis(33);

/// Opens the window and runs until it closes.
pub fn run() {
    if let Some(bundle) = running_app_bundle_path() {
        drop(acknowledge_startup_if_pending(&bundle));
        drop(recover_interrupted_swaps(&bundle));
    }
    drop(std::fs::remove_dir_all(ready::folder()));
    gpui_platform::application()
        .with_assets(Icons)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Cooee".into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(18.), px(25.))),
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
    pub(crate) palette: Palette,
    pub(crate) preferred_dark: Option<bool>,
    pub(crate) link: Option<Link>,
    pub(crate) home: HomePane,
    pub(crate) search: search::Search,
    pub(crate) guard: NavGuard,
    pub(crate) chat: ChatPane,
    pub(crate) groups: Groups,
    pub(crate) parts: parts::Parts,
    pub(crate) notifications: Notifications,
    sheet: Option<Box<dyn sheet::Sheet>>,
    pub(crate) files: FilesPane,
    pub(crate) settings: settings::SettingsState,
    pub(crate) updater: update::UpdaterUi,
    pub(crate) focus: FocusHandle,
    pub(crate) birds: Birds,
    pub(crate) portrait: portrait::Portrait,
    pub(crate) connect: connect::Form,
    pub(crate) error: Option<String>,
    pub(crate) offline: bool,
    pub(crate) started: Instant,
    offset_min: i32,
}

pub(crate) fn now_ms() -> u64 {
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
            this.follow_look(window);
            cx.notify();
        })
        .detach();
        let preferred_dark = Palette::preference(&server::folder());
        let mut desk = Self {
            palette: Palette::of(preferred_dark.unwrap_or(window_dark(window))),
            preferred_dark,
            link: None,
            home: HomePane::default(),
            search: search::Search::default(),
            guard: NavGuard::default(),
            chat: ChatPane::default(),
            groups: Groups::default(),
            parts: parts::Parts::default(),
            notifications: Notifications::start(window, cx),
            sheet: None,
            files: FilesPane::default(),
            settings: settings::SettingsState::default(),
            updater: update::UpdaterUi::default(),
            focus,
            birds: Birds::start(),
            portrait: portrait::Portrait::default(),
            connect: connect::Form::default(),
            error: None,
            offline: false,
            started: Instant::now(),
            offset_min: read_offset().unwrap_or(0),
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
        Self::keep_time(cx);
        desk
    }

    pub(crate) fn follow_look(&mut self, window: &Window) {
        self.palette = Palette::of(self.preferred_dark.unwrap_or(window_dark(window)));
    }

    fn keep_time(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let timer = cx.background_executor().clone();
                timer.timer(Duration::from_mins(30)).await;
                let read = timer.spawn(async { read_offset() }).await;
                let told = this.update(cx, |desk, _| {
                    desk.offset_min = read.unwrap_or(desk.offset_min);
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn clock(&self) -> Clock {
        Clock {
            now_ms: now_ms(),
            offset_min: self.offset_min,
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let mut changed = self.updater.poll();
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
        changed |= self.follow_notifications(cx);
        self.follow_panel(cx);
        for link in self.files.clicked() {
            cx.open_url(&link);
        }
        let jobs = self.bird_jobs();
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
            Heard::Event(id, event) => self.hear_chat(&id, *event, cx),
            Heard::Home => self.reload_home(cx),
            Heard::Alert(alert) => self.hear_alert(&alert, cx),
            Heard::AlertOver(tag) => self.notifications.over(tag),
            Heard::NoAlerts => self.notifications.unsupported(),
            Heard::Connection(state) => {
                self.offline = state != cooee_ffi::models::ConnectionState::Live;
                if !self.offline && matches!(self.chat.reload, Reload::Failed(_)) {
                    self.reload_chat(cx);
                }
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
        let chatting = !self.settings.open && self.chat.open.is_some();
        let shown = self.portrait.profile && chatting;
        let wide = window.viewport_size().width >= px(1050.);
        let file = chatting
            .then(|| self.files_view(wide, window, cx))
            .flatten();
        let sidebar = if self.settings.open {
            self.settings_sidebar(cx)
        } else {
            self.sidebar_view(cx)
        };
        root.relative()
            .child(sidebar)
            .child(main)
            .children(shown.then(|| self.profile_view(wide, cx)))
            .children(file)
            .children(self.chat_menu(cx))
            .children(self.group_layers(cx))
            .children(self.signin_menu(cx))
            .children(self.sheet_view(cx))
    }
}
