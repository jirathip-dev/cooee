use std::{path::PathBuf, sync::Arc, time::Duration};

use cooee_core::{Device, Devices, pairing::Pairing};
use futures_util::{StreamExt, stream};
use tokio::{sync::mpsc, time::timeout};

use super::Revoked;

fn scratch(name: &str) -> PathBuf {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-revoked-{name}-{}", std::process::id())),
    );
    std::fs::remove_dir_all(&dir).ok();
    dir
}

fn paired(cli: &Devices) -> Device {
    let token = cli.claim(&cli.pair(0).unwrap(), "x", 0).unwrap().unwrap();
    cli.find(&token, 0).unwrap().unwrap()
}

#[tokio::test]
async fn an_event_after_a_removal_is_never_sent_even_before_the_next_sweep() {
    let dir = scratch("event");
    let cli = Devices::new(&dir);
    let device = paired(&cli);
    let revoked = Revoked::new(Devices::new(&dir), Arc::new(Pairing::default()));
    let (tx, rx) = mpsc::unbounded_channel();
    let events = stream::unfold(rx, |mut rx| async { rx.recv().await.map(|e| (e, rx)) });
    let mut open = Box::pin(revoked.until(device.clone(), events, Some("locked")));
    tx.send("before").unwrap();
    assert_eq!(open.next().await, Some("before"));
    assert!(cli.remove(&device.id).unwrap());
    tx.send("after").unwrap();
    assert_eq!(open.next().await, Some("locked"));
    assert_eq!(open.next().await, None);
    assert!(tx.is_closed(), "its source is dropped with it");
}

#[tokio::test]
async fn a_silent_stream_ends_when_another_process_removes_its_device_and_others_stay() {
    let dir = scratch("silent");
    let cli = Devices::new(&dir);
    let (gone, kept) = (paired(&cli), paired(&cli));
    let revoked = Revoked::watched(Devices::new(&dir), Arc::new(Pairing::default()));
    let mut ends = Box::pin(revoked.until(gone.clone(), stream::pending::<()>(), None));
    let mut stays = Box::pin(revoked.until(kept, stream::pending::<()>(), None));
    assert!(cli.remove(&gone.id).unwrap());
    let ended = timeout(Duration::from_secs(20), ends.next()).await;
    assert_eq!(ended, Ok(None));
    let open = timeout(Duration::from_millis(50), stays.next()).await;
    assert!(open.is_err(), "the other device keeps its stream");
}

#[tokio::test]
async fn a_stream_opened_as_its_device_is_removed_ends_at_once() {
    let dir = scratch("opening");
    let cli = Devices::new(&dir);
    let device = paired(&cli);
    let revoked = Revoked::new(Devices::new(&dir), Arc::new(Pairing::default()));
    assert!(cli.remove(&device.id).unwrap());
    revoked.sweep().unwrap();
    let mut open = Box::pin(revoked.until(device, stream::pending::<()>(), None));
    let ended = timeout(Duration::from_secs(20), open.next()).await;
    assert_eq!(ended, Ok(None));
}
