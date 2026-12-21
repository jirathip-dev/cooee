//! Non-blocking GPUI updater integration: background Tokio check/install worker, subtle
//! sidebar update indicator, and Settings panel update controls.

use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, channel};

use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tokio::runtime::{Builder, Runtime};

use super::Desk;
use super::settings::{pill, section};
use super::style::{MONO, color};
use crate::model::updater::{
    AvailableUpdate, BuildInfo, CheckOutcome, InstallStage, NO_UPDATE_CHECK_ENV, UpdateState,
    UpdaterConfig, check_for_update, install_update, running_app_bundle_path,
    should_run_startup_update_check,
};

/// Event emitted from the background updater task to the GPUI window.
#[derive(Debug)]
enum UpdateEvent {
    State(UpdateState),
    SilentCheckDone(Result<CheckOutcome, String>),
    QuitForRelaunch { tag: String },
}

/// Window-owned state for the non-blocking in-app updater.
pub(super) struct UpdaterUi {
    pub state: UpdateState,
    tx: Sender<UpdateEvent>,
    rx: Receiver<UpdateEvent>,
    should_quit: bool,
}

impl Default for UpdaterUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        Self {
            state: UpdateState::Idle,
            tx,
            rx,
            should_quit: false,
        }
    }
}

impl UpdaterUi {
    /// Drains pending background updater events; returns `true` if UI state changed.
    pub(super) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(ev) = self.rx.try_recv() {
            changed = true;
            match ev {
                UpdateEvent::State(next) => self.state = next,
                UpdateEvent::SilentCheckDone(Ok(CheckOutcome::Available(update))) => {
                    self.state = UpdateState::Available(update);
                }
                UpdateEvent::SilentCheckDone(Ok(CheckOutcome::UpToDate { latest_tag })) => {
                    self.state = UpdateState::UpToDate { latest_tag };
                }
                UpdateEvent::SilentCheckDone(Err(_)) => {
                    // Silent startup checks fail quietly so offline launches stay noise-free.
                    if matches!(self.state, UpdateState::Checking) {
                        self.state = UpdateState::Idle;
                    }
                }
                UpdateEvent::QuitForRelaunch { tag } => {
                    self.state = UpdateState::Restarting { tag };
                    self.should_quit = true;
                }
            }
        }
        changed
    }

    pub(super) fn take_should_quit(&mut self) -> bool {
        std::mem::take(&mut self.should_quit)
    }
}

fn updater_runtime() -> Result<&'static Runtime, String> {
    static RT: OnceLock<Result<Runtime, String>> = OnceLock::new();
    match RT.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("cooee-updater")
            .enable_all()
            .build()
            .map_err(|e| format!("starting updater runtime: {e}"))
    }) {
        Ok(rt) => Ok(rt),
        Err(e) => Err(e.clone()),
    }
}

impl Desk {
    /// Runs a silent background update check on launch when packaged as a release `.app` bundle.
    pub(super) fn maybe_startup_update_check(&mut self) {
        let disabled =
            std::env::var_os(NO_UPDATE_CHECK_ENV).is_some_and(|v| !v.is_empty() && v != "0");
        let bundle = running_app_bundle_path();
        if should_run_startup_update_check(&BuildInfo::current(), bundle.as_deref(), disabled) {
            self.start_update_check(true);
        }
    }

    /// Triggers an explicit or silent background check against GitHub Releases.
    pub(super) fn start_update_check(&mut self, silent: bool) {
        if !silent && !self.updater.state.begin_check() {
            return;
        }
        let rt = match updater_runtime() {
            Ok(rt) => rt,
            Err(e) => {
                if !silent {
                    self.updater.state = UpdateState::Error(e);
                }
                return;
            }
        };
        let tx = self.updater.tx.clone();
        rt.spawn(async move {
            let outcome = check_for_update(&UpdaterConfig::default()).await;
            let ev = if silent {
                UpdateEvent::SilentCheckDone(outcome)
            } else {
                match outcome {
                    Ok(CheckOutcome::Available(u)) => UpdateEvent::State(UpdateState::Available(u)),
                    Ok(CheckOutcome::UpToDate { latest_tag }) => {
                        UpdateEvent::State(UpdateState::UpToDate { latest_tag })
                    }
                    Err(err) => UpdateEvent::State(UpdateState::Error(err)),
                }
            };
            drop(tx.send(ev));
        });
    }

    /// Downloads, verifies, swaps, and relaunches `update` in the background.
    pub(super) fn install_available_update(
        &mut self,
        update: AvailableUpdate,
        cx: &mut Context<Self>,
    ) {
        let Some(live_app) = running_app_bundle_path() else {
            self.updater.state = UpdateState::Error(
                "In-app updates require running Cooee from Cooee.app.".to_owned(),
            );
            cx.notify();
            return;
        };
        if !self.updater.state.begin_install(&update.tag) {
            return;
        }
        cx.notify();
        let rt = match updater_runtime() {
            Ok(rt) => rt,
            Err(e) => {
                self.updater.state = UpdateState::Error(e);
                cx.notify();
                return;
            }
        };
        let tx = self.updater.tx.clone();
        rt.spawn(async move {
            let tag = update.tag.clone();
            let progress_tx = tx.clone();
            let result = install_update(&update, &live_app, move |stage: InstallStage| {
                drop(
                    progress_tx.send(UpdateEvent::State(UpdateState::Installing {
                        tag: tag.clone(),
                        stage,
                    })),
                );
            })
            .await;
            let ev = match result {
                Ok(done) => UpdateEvent::QuitForRelaunch { tag: done.tag },
                Err(err) => UpdateEvent::State(UpdateState::Error(err)),
            };
            drop(tx.send(ev));
        });
    }

    /// Subtle non-blocking sidebar indicator shown only when an update is available or installing.
    pub(super) fn sidebar_update_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let p = self.palette;
        let inner = match &self.updater.state {
            UpdateState::Available(update) => {
                let pending = update.clone();
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(color(p.foreground))
                            .child(format!("Update available · {}", update.tag)),
                    )
                    .child(
                        pill("Update", true, p)
                            .id("sidebar-update-install")
                            .on_click(cx.listener(move |desk, _, _, cx| {
                                desk.install_available_update(pending.clone(), cx);
                            })),
                    )
            }
            UpdateState::Installing { tag, stage } => div()
                .text_size(px(12.))
                .text_color(color(p.amber))
                .child(format!("Updating to {tag}: {}", stage.label())),
            UpdateState::Restarting { tag } => div()
                .text_size(px(12.))
                .text_color(color(p.green))
                .child(format!("Updated to {tag} · relaunching…")),
            UpdateState::Idle
            | UpdateState::Checking
            | UpdateState::UpToDate { .. }
            | UpdateState::Error(_) => return None,
        };
        Some(
            div()
                .px(px(18.))
                .py(px(10.))
                .border_t_1()
                .border_color(color(p.line))
                .bg(color(p.card))
                .child(inner)
                .into_any_element(),
        )
    }

    /// Updates card rendered inside Settings (`⚙`).
    pub(super) fn settings_updates(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let build = BuildInfo::current().display_version();
        let (status_text, status_color) = self.update_status_line();
        let actions = self.update_action_row(cx);
        section(p, "Updates")
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_family(MONO)
                            .text_size(px(13.))
                            .child(format!("Cooee {build}")),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(color(status_color))
                            .child(status_text),
                    ),
            )
            .child(actions)
    }

    fn update_status_line(&self) -> (String, u32) {
        let p = self.palette;
        match &self.updater.state {
            UpdateState::Idle => ("Ready".to_owned(), p.mute),
            UpdateState::Checking => ("Checking GitHub Releases…".to_owned(), p.mute),
            UpdateState::UpToDate { latest_tag } => {
                let msg = latest_tag.as_deref().map_or_else(
                    || "Up to date".to_owned(),
                    |tag| format!("Up to date ({tag})"),
                );
                (msg, p.green)
            }
            UpdateState::Available(u) => (format!("Update available: {}", u.tag), p.lead),
            UpdateState::Installing { tag, stage } => {
                (format!("{tag} · {}", stage.label()), p.amber)
            }
            UpdateState::Restarting { tag } => (format!("Relaunching {tag}…"), p.green),
            UpdateState::Error(err) => (err.clone(), p.red),
        }
    }

    fn update_action_row(&self, cx: &mut Context<Self>) -> Div {
        let p = self.palette;
        let mut row = div().flex().items_center().gap(px(8.));
        if let UpdateState::Available(update) = &self.updater.state {
            let pending = update.clone();
            row = row.child(
                pill("Install & Restart", true, p)
                    .id("settings-update-install")
                    .on_click(cx.listener(move |desk, _, _, cx| {
                        desk.install_available_update(pending.clone(), cx);
                    })),
            );
        }
        let busy = matches!(
            self.updater.state,
            UpdateState::Checking | UpdateState::Installing { .. } | UpdateState::Restarting { .. }
        );
        if !busy {
            row = row.child(
                pill("Check for updates", false, p)
                    .id("settings-update-check")
                    .on_click(cx.listener(|desk, _, _, cx| {
                        desk.start_update_check(false);
                        cx.notify();
                    })),
            );
        }
        row
    }
}
