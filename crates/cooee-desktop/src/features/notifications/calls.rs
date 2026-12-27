use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use cooee_proto::api::Alert;
use cooee_viewer::mac::{self, Awake, Proof};
use gpui::{AnyWindowHandle, Context, SystemNotification, SystemNotificationAction, Window};

use super::state::{ALLOW, Answer, Click, DENY, Notices, Owner, Permission, Presence};
use crate::app::Desk;
use crate::features::chat::approve::send_answer;
use crate::features::devices::passkey::{kept_key, touch_id};
use crate::shared::{link::Link, server};

const CHECK: Duration = Duration::from_secs(1);
const LOOK: Duration = Duration::from_secs(5);

enum Told {
    Permission(Permission),
    Clicked(String, Option<String>),
    Proved(u64, Box<Answer>, Proof),
}

pub(crate) struct Notifications {
    pub(super) notices: Notices,
    front: bool,
    window: AnyWindowHandle,
    tx: Sender<Told>,
    rx: Receiver<Told>,
    gone: Vec<String>,
    asked: bool,
    server: u64,
    awake: Option<Awake>,
    check: Duration,
    look: Duration,
}

impl From<mac::Permission> for Permission {
    fn from(said: mac::Permission) -> Self {
        match said {
            mac::Permission::Unasked => Self::Unasked,
            mac::Permission::Allowed => Self::Allowed,
            mac::Permission::Blocked => Self::Blocked,
            mac::Permission::Unavailable => Self::Unavailable,
        }
    }
}

fn presence() -> Presence {
    Presence {
        idle: mac::idle(),
        locked: mac::locked(),
    }
}

fn posted(alert: &Alert) -> SystemNotification {
    let button = |id: &'static str, label: &'static str| SystemNotificationAction {
        id: id.into(),
        label: label.into(),
    };
    let actions = if alert.ask.is_some() {
        vec![button(ALLOW, "Allow once"), button(DENY, "Deny")]
    } else {
        Vec::new()
    };
    SystemNotification {
        tag: alert.tag.clone().into(),
        title: alert.title.clone().into(),
        body: alert.body.clone().into(),
        actions,
    }
}

impl Notifications {
    pub(crate) fn start(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let (tx, rx) = channel();
        let clicked = tx.clone();
        cx.on_system_notification_response(move |r, _| {
            let button = r.action_id.map(|id| id.to_string());
            clicked.send(Told::Clicked(r.tag.to_string(), button)).ok();
        });
        cx.observe_window_activation(window, |desk, window, _| {
            desk.notifications.front = window.is_window_active();
        })
        .detach();
        Self {
            notices: Notices::load(&server::folder()),
            front: window.is_window_active(),
            window: window.window_handle(),
            tx,
            rx,
            gone: Vec::new(),
            asked: false,
            server: 0,
            awake: None,
            check: Duration::ZERO,
            look: Duration::ZERO,
        }
    }

    pub(crate) const fn on(&self) -> bool {
        self.notices.on()
    }

    pub(crate) const fn unsupported(&mut self) {
        self.notices.too_old = true;
    }

    pub(crate) fn over(&mut self, tag: String) {
        self.notices.over(&tag);
        self.gone.push(tag);
    }

    pub(crate) fn leave(&mut self) {
        self.server += 1;
        self.gone.extend(self.notices.leave());
        self.awake = None;
    }

    fn look_again(&self) {
        let tx = self.tx.clone();
        mac::permission(move |said| {
            tx.send(Told::Permission(said.into())).ok();
        });
    }

    fn ask(&mut self) {
        self.asked = true;
        let tx = self.tx.clone();
        mac::ask_permission(move || {
            let tx = tx.clone();
            mac::permission(move |said| {
                tx.send(Told::Permission(said.into())).ok();
            });
        });
    }
}

impl Desk {
    fn front_chat(&self) -> Option<String> {
        let chatting = self.notifications.front && !self.settings.open;
        let open = self.chat.open.as_ref();
        let open = open.filter(|_| chatting && self.search.visit.is_none());
        open.map(|chat| chat.thread.clone())
    }

    fn read_chat(&self) -> Option<String> {
        let front = self.front_chat()?;
        presence().reads(Some(&front)).map(str::to_owned)
    }

    pub(crate) fn hear_alert(&mut self, alert: &Alert, cx: &mut Context<Self>) {
        let front = self.read_chat();
        if self.notifications.notices.takes(alert, front.as_deref()) {
            self.put_up(alert, cx);
        }
    }

    fn put_up(&mut self, alert: &Alert, cx: &Context<Self>) {
        self.notifications.gone.retain(|tag| *tag != alert.tag);
        cx.show_system_notification(posted(alert));
    }

    fn show_notice(&mut self, alert: Alert, cx: &mut Context<Self>) {
        self.put_up(&alert, cx);
        self.notifications.notices.keep(alert);
    }

    pub(crate) fn settle_notifications(&mut self, cx: &mut Context<Self>) {
        let (home, page) = (&self.home, self.guard.open_ticket());
        let notices = &mut self.notifications.notices;
        let due = notices.due(page, |id| home.row(id).is_some());
        let lane = |thread: &str| home.row(thread).map(|r| r.lane);
        let gone = self.notifications.notices.answered(lane);
        self.notifications.gone.extend(gone);
        if let Some(chat) = due {
            self.open(chat, cx);
        }
    }

    pub(crate) fn follow_notifications(&mut self, cx: &mut Context<Self>) -> bool {
        let told: Vec<Told> = self.notifications.rx.try_iter().collect();
        let mut changed = false;
        for t in told {
            changed |= self.told(t, cx);
        }
        if self.notifications.notices.any()
            && let Some(front) = self.read_chat()
        {
            let seen = self.notifications.notices.seen(&front);
            self.notifications.gone.extend(seen);
        }
        for tag in self.notifications.gone.drain(..) {
            cx.dismiss_system_notification(&tag).detach();
        }
        let now = self.started.elapsed();
        if self.link.is_some() && now >= self.notifications.check {
            self.notifications.check = now + CHECK;
            self.check_notifications(now, cx);
        }
        changed
    }

    fn check_notifications(&mut self, now: Duration, cx: &mut Context<Self>) {
        let chat = self.front_chat();
        let n = &mut self.notifications;
        if now >= n.look {
            n.look = now + LOOK;
            n.look_again();
        }
        if n.notices.on() && !n.asked && n.notices.permission == Permission::Unasked {
            n.ask();
        }
        if !n.notices.work() {
            n.awake = None;
        } else if n.awake.is_none() {
            n.awake = Some(Awake::start("Notifications from your bots"));
        }
        if let Some(owner) = n.notices.claim(now, chat, presence()) {
            let here = match owner {
                Owner::Here(here) => Some(here),
                Owner::Left => None,
            };
            let call = async move |c: std::sync::Arc<cooee_ffi::client::CooeeClient>| {
                c.mac_here(here).await
            };
            self.call_handled(cx, call, |_, _, _| {}, |_, _, _| {});
        }
    }

    fn told(&mut self, told: Told, cx: &mut Context<Self>) -> bool {
        match told {
            Told::Permission(said) => {
                let was = std::mem::replace(&mut self.notifications.notices.permission, said);
                return was != said;
            }
            Told::Clicked(tag, button) => {
                let home = &self.home;
                let known = |id: &str| home.data.as_ref().map(|_| home.row(id).is_some());
                let notices = &mut self.notifications.notices;
                match notices.clicked(&tag, button.as_deref(), known) {
                    Click::Answer(answer) => self.prove(answer, cx),
                    Click::Open(thread) => {
                        self.come_forward(cx);
                        self.open(thread, cx);
                    }
                    Click::Later(thread) => {
                        self.come_forward(cx);
                        let page = self.guard.open_ticket();
                        self.notifications.notices.open_later(thread, page);
                    }
                    Click::Front => self.come_forward(cx),
                }
            }
            Told::Proved(server, ..) if server != self.notifications.server => {}
            Told::Proved(_, answer, proof) if self.notifications.notices.waits(&answer) => {
                match proof {
                    Proof::Owner => self.answer_notice(answer, cx),
                    Proof::Cancelled => self.answer_missed(&answer, answer.alert.clone(), cx),
                    Proof::Failed(why) => self.answer_missed(&answer, answer.missed(&why), cx),
                }
            }
            Told::Proved(..) => {}
        }
        true
    }

    fn come_forward(&self, cx: &mut Context<Self>) {
        cx.activate(true);
        let window = self.notifications.window;
        cx.defer(move |cx| {
            window
                .update(cx, |_, window, _| window.activate_window())
                .ok();
        });
    }

    fn prove(&self, answer: Box<Answer>, cx: &Context<Self>) {
        let Some(link) = self.link.as_ref() else {
            return;
        };
        let (tx, server) = (self.notifications.tx.clone(), self.notifications.server);
        let proof = link.while_open(touch_id(answer.reason()));
        cx.spawn(async move |_, _| {
            if let Some(proof) = proof.await {
                tx.send(Told::Proved(server, answer, proof)).ok();
            }
        })
        .detach();
    }

    fn answer_missed(&mut self, answer: &Answer, again: Alert, cx: &mut Context<Self>) {
        if self.notifications.notices.given(answer) {
            self.show_notice(again, cx);
        }
    }

    fn answer_notice(&mut self, answer: Box<Answer>, cx: &mut Context<Self>) {
        self.notifications.notices.sent(&answer);
        let sent = answer.clone();
        let background = cx.background_executor().clone();
        self.call_proven(
            cx,
            async move |c| {
                let key = async || background.spawn(async { kept_key() }).await;
                let proven = sent.give.face_id.then_some(async || Proof::Owner);
                let give = (sent.give.option, None);
                send_answer(&c, (&sent.thread, sent.item), give, key, proven).await
            },
            move |desk, sent, cx| match sent {
                Ok(()) => {
                    desk.notifications.notices.given(&answer);
                }
                Err(why) => desk.answer_missed(&answer, answer.missed(&why.to_string()), cx),
            },
        );
    }

    pub(super) fn load_notifications(&self, _: &mut Context<Self>) {
        self.notifications.look_again();
    }

    pub(super) fn turn_notifications(&mut self, on: bool, cx: &mut Context<Self>) {
        self.error = None;
        let n = &mut self.notifications;
        if n.notices.turn(on, &server::folder()).is_err() {
            self.error = Some("Couldn’t save this for next time.".into());
        }
        let link = self.link.as_mut();
        if on {
            n.asked = false;
            n.look_again();
            if let Some(Err(e)) = link.map(Link::watch_alerts) {
                self.error = Some(e.to_string());
            }
        } else {
            n.leave();
            if let Some(link) = link {
                link.unwatch_alerts();
            }
        }
        cx.notify();
    }
}
