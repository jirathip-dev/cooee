use std::cell::Cell;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::http::Uri;
use axum::routing::post;
use cooee_ffi::models::Server;
use cooee_proto::api::codec;
use cooee_proto::pairing::NewPasskey;
use tokio::sync::{Notify, Semaphore};

use super::*;
use crate::features::chat::approve::send_answer;
use crate::shared::link::Link;

fn key() -> DeviceKey {
    DeviceKey::from_bytes(&[9; 32]).unwrap()
}

type Calls = Arc<Mutex<Vec<String>>>;

struct Door {
    knocked: Notify,
    open: Semaphore,
}

impl Door {
    fn new(open: usize) -> Arc<Self> {
        Arc::new(Self {
            knocked: Notify::new(),
            open: Semaphore::new(open),
        })
    }
}

async fn cooee(known: &[String]) -> (Arc<CooeeClient>, Calls) {
    cooee_behind(known, Door::new(1)).await
}

async fn cooee_behind(known: &[String], door: Arc<Door>) -> (Arc<CooeeClient>, Calls) {
    cooee_knowing(Arc::new(Mutex::new(known.to_vec())), door).await
}

async fn cooee_knowing(
    known: Arc<Mutex<Vec<String>>>,
    door: Arc<Door>,
) -> (Arc<CooeeClient>, Calls) {
    let calls = Calls::default();
    let (asked, saved, sent) = (calls.clone(), calls.clone(), calls.clone());
    let challenge = move || async move {
        let n = {
            let mut calls = asked.lock().unwrap();
            calls.push("challenge".into());
            calls.len()
        };
        door.knocked.notify_one();
        drop(door.open.acquire().await);
        let ids = serde_json::to_string(&*known.lock().unwrap()).unwrap();
        format!(r#"{{"challenge":"c{n}","ids":{ids}}}"#)
    };
    let save = move |body: Bytes| async move {
        let new: NewPasskey = codec::decode(&body).unwrap();
        saved.lock().unwrap().push(format!("save {}", new.id));
        r#"{"text":"passkey saved"}"#
    };
    let other = move |uri: Uri| async move {
        sent.lock().unwrap().push(uri.path().to_owned());
        "{}"
    };
    let app = Router::new()
        .fallback(other)
        .route("/api/v1/passkey/challenge", post(challenge))
        .route("/api/v1/passkeys", post(save));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let token = Some("tok".to_owned());
    let client = CooeeClient::new(Server { url, token }, "Mac".into(), 10).unwrap();
    (client, calls)
}

fn called(calls: &Calls) -> Vec<String> {
    calls.lock().unwrap().clone()
}

async fn unasked() -> Proof {
    panic!("Touch ID was asked for")
}

#[tokio::test(flavor = "multi_thread")]
async fn a_proof_is_signed_for_a_fresh_challenge_only_after_touch_id() {
    let (client, calls) = cooee(&[key().id()]).await;
    let kept = async || Ok(Some(key()));
    let seen = calls.clone();
    let confirm = async || {
        seen.lock().unwrap().push("touch".into());
        Proof::Owner
    };
    let proof = prove(&client, kept, confirm).await.unwrap();
    assert_eq!(called(&calls), ["challenge", "touch", "challenge"]);
    let data = String::from_utf8(cooee_auth::pairing::b64(&proof.client)).unwrap();
    assert!(data.contains(r#""c3""#), "{data}");
    assert_eq!(proof.id, key().id());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cancel_or_a_failed_touch_id_signs_nothing_and_says_nothing_was_allowed() {
    let (client, calls) = cooee(&[key().id()]).await;
    let kept = async || Ok(Some(key()));
    let cancelled = prove(&client, kept, async || Proof::Cancelled).await;
    let cancelled = cancelled.unwrap_err();
    assert_eq!(cancelled, Refused::Cancelled);
    assert!(cancelled.to_string().contains("nothing was allowed"));
    let failed = async || Proof::Failed("Passcode not set.".into());
    let failed = prove(&client, kept, failed).await.unwrap_err();
    assert_eq!(failed.to_string(), "Nothing was allowed. Passcode not set.");
    assert_eq!(called(&calls), ["challenge", "challenge"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_mac_without_a_passkey_makes_none_by_itself_and_points_to_devices() {
    let (client, calls) = cooee(&["another".to_owned()]).await;
    let none = prove(&client, async || Ok(None), unasked).await;
    assert_eq!(none, Err(Refused::NoPasskey));
    let removed = prove(&client, async || Ok(Some(key())), unasked).await;
    assert_eq!(removed, Err(Refused::NoPasskey));
    assert!(Refused::NoPasskey.to_string().contains("Settings, Devices"));
    assert_eq!(called(&calls), ["challenge"], "nothing was saved");
    let locked = async || Err(io::Error::other("the keychain is locked"));
    let locked = prove(&client, locked, unasked).await.unwrap_err();
    assert_eq!(
        locked.to_string(),
        "Nothing was allowed. the keychain is locked"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_removed_while_touch_id_is_open_signs_and_sends_nothing() {
    for asks in [Asks::Bot, Asks::Device] {
        let known = Arc::new(Mutex::new(vec![key().id()]));
        let (client, calls) = cooee_knowing(known.clone(), Door::new(1)).await;
        let removed = async || {
            known.lock().unwrap().clear();
            Proof::Owner
        };
        let sent = answer(&client, asks, removed).await;
        assert_eq!(sent, Err(Refused::NoPasskey), "{asks:?}");
        assert_eq!(called(&calls), ["challenge", "challenge"], "{asks:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_passkey_is_made_after_touch_id_and_saved_once() {
    let (client, calls) = cooee(&[]).await;
    let unmade = async || panic!("a key was made");
    let cancelled = make(&client, unmade, async || Proof::Cancelled).await;
    assert_eq!(
        cancelled.unwrap_err(),
        "You cancelled, so no passkey was made."
    );
    assert_eq!(called(&calls), [""; 0]);
    make(&client, async || Ok(key()), async || Proof::Owner)
        .await
        .unwrap();
    let saved = format!("save {}", key().id());
    assert_eq!(called(&calls), ["challenge".to_owned(), saved]);
    let (client, calls) = cooee(&[key().id()]).await;
    make(&client, async || Ok(key()), async || Proof::Owner)
        .await
        .unwrap();
    assert_eq!(called(&calls), ["challenge"], "the server has it");
}

#[derive(Debug, Clone, Copy)]
enum Asks {
    Bot,
    Device,
    Passkey,
}

async fn answer(
    client: &CooeeClient,
    asks: Asks,
    confirm: impl AsyncFnOnce() -> Proof,
) -> Result<(), Refused> {
    let kept = async || Ok(Some(key()));
    let allow = ("allow".to_owned(), None);
    let new = async || Ok(DeviceKey::from_bytes(&[8; 32]).unwrap());
    match asks {
        Asks::Bot => send_answer(client, ("t", 4), allow, kept, Some(confirm)).await,
        Asks::Device => let_in(client, "d1".into(), kept, confirm).await,
        Asks::Passkey => make(client, new, confirm).await.map_err(unproven),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_left_before_it_answers_never_opens_touch_id() {
    for asks in [Asks::Bot, Asks::Device] {
        let door = Door::new(0);
        let (client, calls) = cooee_behind(&[key().id()], door.clone()).await;
        let link = Link::new(client.server()).unwrap();
        let work = link.while_open(answer(&client, asks, unasked));
        let leave = async {
            door.knocked.notified().await;
            drop(link);
            door.open.add_permits(1);
        };
        let (done, ()) = tokio::join!(work, leave);
        assert_eq!(done, None, "{asks:?}");
        assert_eq!(called(&calls), ["challenge"], "{asks:?}");
    }
}

async fn touched(asks: Asks, leaves: bool) -> (Option<Result<(), Refused>>, Vec<String>) {
    let (client, calls) = cooee(&[key().id()]).await;
    let link = Link::new(client.server()).unwrap();
    let open = Cell::new(None);
    let touch = async || {
        if leaves {
            drop(open.take());
        }
        tokio::task::yield_now().await;
        Proof::Owner
    };
    let work = link.while_open(answer(&client, asks, touch));
    open.set(Some(link));
    let done = work.await;
    (done, called(&calls))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_left_while_touch_id_is_open_is_sent_nothing() {
    let saved = format!("save {}", DeviceKey::from_bytes(&[8; 32]).unwrap().id());
    let bot = ["challenge", "challenge", "/api/v1/threads/t/approve"];
    let device = ["challenge", "challenge", "/api/v1/pair/answer"];
    for (asks, before, all) in [
        (Asks::Bot, 1, &bot[..]),
        (Asks::Device, 1, &device[..]),
        (Asks::Passkey, 0, &["challenge", &saved][..]),
    ] {
        let (done, calls) = touched(asks, false).await;
        assert!(done.is_some(), "{asks:?}");
        assert_eq!(calls, all, "{asks:?}");
        let (done, calls) = touched(asks, true).await;
        assert_eq!(done, None, "{asks:?}");
        assert_eq!(calls, all[..before], "{asks:?}");
    }
}
