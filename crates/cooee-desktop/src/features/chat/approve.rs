use std::io;

use cooee_auth::pairing::DeviceKey;
use cooee_ffi::client::CooeeClient;
use cooee_proto::api::Approve;
use cooee_proto::shed_proto::ApprovalOption;
use cooee_proto::{Asked, ChatCard, Detail};
use cooee_viewer::mac::Proof;
use gpui::Context;
use serde::de::IgnoredAny;

use crate::app::Desk;
use crate::features::devices::passkey::{Refused, kept_key, prove, touch_id};
use crate::shared::exact::{plain, quoted};
use crate::shared::link::segment;

fn prose(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    (!text.is_empty()).then(|| plain(text))
}

fn exact(says: &str, text: &str) -> Option<String> {
    (!text.is_empty()).then(|| format!("{says} {}", quoted(&[text])))
}

fn touches(paths: &[String]) -> Option<String> {
    (!paths.is_empty()).then(|| format!("It touches {}", quoted(paths)))
}

fn permission(option: &ApprovalOption) -> String {
    let name = plain(&option.name);
    let mut letters = name.chars();
    let first = letters.next().into_iter().flat_map(char::to_lowercase);
    first.chain(letters).collect()
}

fn asks(card: &ChatCard) -> Vec<Option<String>> {
    const DETAILS: &str = "The details are";
    let words = |text: &Option<String>| text.as_deref().and_then(prose);
    let place = |folder: &Option<String>| exact("In", folder.as_deref().unwrap_or_default());
    match card {
        ChatCard::Approval {
            persona,
            subject,
            folder,
            why,
            paths,
            outside,
            detail,
            ..
        } => {
            let named = paths == std::slice::from_ref(subject);
            let sentence = persona.as_ref().map(|p| prose(&p.sentence));
            vec![
                outside.then(|| "This is outside its own space".to_owned()),
                touches(paths).filter(|_| !named),
                sentence.unwrap_or_else(|| words(why)),
                exact(DETAILS, detail.as_deref().unwrap_or_default()),
                place(folder),
            ]
        }
        ChatCard::Run {
            command,
            folder,
            why,
            paths,
            ..
        } => vec![
            exact("It runs", command),
            place(folder),
            touches(paths),
            words(why),
        ],
        ChatCard::Config { diff, .. } => vec![exact("It changes", diff)],
        ChatCard::Proposal { detail, .. } => vec![exact(DETAILS, detail)],
        _ => {
            let said = card.details().into_iter().map(|d| match d {
                Detail::Say(text) => prose(&text),
                Detail::Code(text) => exact(DETAILS, &text),
            });
            said.collect()
        }
    }
}

pub(super) fn reason(card: &ChatCard, ask: &Asked, option: &ApprovalOption) -> String {
    let about = if ask.title.trim().is_empty() {
        "what the bot asks for".to_owned()
    } else {
        quoted(&[&ask.title])
    };
    let gives = match (option.kind.as_str(), option.id.as_str()) {
        ("allow_once", _) => format!("allow {about} this once"),
        ("", "approve") => format!("allow {about}"),
        _ => format!("{}. It now asks for {about}", permission(option)),
    };
    let said = std::iter::once(gives).chain(asks(card).into_iter().flatten());
    said.collect::<Vec<_>>().join(". ")
}

pub(crate) async fn send_answer(
    client: &CooeeClient,
    (thread, item): (&str, u64),
    (option, value): (String, Option<String>),
    key: impl AsyncFnOnce() -> io::Result<Option<DeviceKey>>,
    confirm: Option<impl AsyncFnOnce() -> Proof>,
) -> Result<(), Refused> {
    let passkey = match confirm {
        Some(confirm) => Some(prove(client, key, confirm).await?),
        None => None,
    };
    let body = Approve {
        item,
        option,
        value,
        passkey,
    };
    let path = format!("/threads/{}/approve", segment(thread));
    client.post_typed::<_, IgnoredAny>(&path, body).await?;
    Ok(())
}

impl Desk {
    pub(crate) fn approve(
        &mut self,
        (thread, item): (String, u64),
        option: String,
        value: Option<String>,
        proof: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if !self.chat.answers.start(&thread, item) {
            return;
        }
        let to = thread.clone();
        let background = cx.background_executor().clone();
        let open = self.chat.open.as_ref().map(|c| c.thread.clone());
        self.call_proven(
            cx,
            async move |c| {
                let key = async || background.spawn(async { kept_key() }).await;
                let confirm = proof.map(|reason| async || touch_id(reason).await);
                send_answer(&c, (&to, item), (option, value), key, confirm).await
            },
            move |desk, sent, _| desk.answered((&thread, item), open.as_deref(), sent.err()),
        );
    }

    fn answered(&mut self, ask: (&str, u64), open: Option<&str>, refused: Option<Refused>) {
        let (thread, item) = ask;
        self.chat.answers.end(thread, item, refused.clone());
        let Some(why) = refused else {
            self.chat.fields.forget(thread, item);
            self.error = None;
            return;
        };
        let clock = self.clock();
        let here = self.chat.open.as_ref();
        let here = here.filter(|c| Some(c.thread.as_str()) == open);
        if here.is_some_and(|c| !c.waits_on(ask, clock)) {
            self.error = Some(why.to_string());
        }
    }
}

#[cfg(test)]
mod tests;
