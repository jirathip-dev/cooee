//! Pairing, requests, passkeys and the file's lock and cache.

use std::{fs, os::unix::fs::FileExt};

use super::*;
use crate::{sha256, write_private};

fn scratch(name: &str) -> Devices {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-devices-{name}-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    Devices::new(&dir)
}

#[test]
fn another_process_waits_while_a_change_is_in_progress() {
    let d = scratch("lock");
    d.pair(0).unwrap();
    let other = d.change(|_| {
        let lock = fs::File::create(crate::bytes::lock_of(&d.path))?;
        Ok(lock.try_lock())
    });
    assert!(
        matches!(other.unwrap(), Err(fs::TryLockError::WouldBlock)),
        "the CLI's approve can't land between the server's load and save"
    );
}

#[test]
fn the_lock_is_owner_only_named_after_the_whole_file_and_an_older_wide_one_is_narrowed() {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    let d = scratch("lock-mode");
    let lock = crate::bytes::lock_of(&d.path);
    assert_eq!(lock.file_name().unwrap(), "devices.json.lock");
    d.pair(0).unwrap();
    assert_eq!(mode(&lock), 0o600);
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
    d.pair(1).unwrap();
    assert_eq!(mode(&lock), 0o600);
}

#[test]
fn pair_use_remove_and_only_hashes_on_disk() {
    let d = scratch("flow");
    let code = d.pair(1000).unwrap();
    assert_eq!(code.len(), 6);
    let token = d
        .claim(&code, "Mozilla/5.0 (iPhone)", 2000)
        .unwrap()
        .unwrap();
    assert_eq!(d.claim(&code, "x", 2000).unwrap(), None);
    let found = d.find(&token, 3000).unwrap().unwrap();
    assert_eq!(found.label, "iPhone");
    assert_eq!(d.find("not-a-token", 3000).unwrap(), None);

    let disk = fs::read_to_string(&d.path).unwrap();
    assert!(!disk.contains(&token) && !disk.contains(&code), "{disk}");
    assert!(disk.contains(&sha256(token.as_bytes())));
    let mode = fs::metadata(&d.path).unwrap().permissions();
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&mode) & 0o777,
        0o600
    );

    assert!(d.remove(&found.id).unwrap());
    assert_eq!(d.find(&token, 4000).unwrap(), None);
    assert_eq!(d.list().unwrap(), Vec::new());
}

#[test]
fn expired_and_guessed_codes_are_refused() {
    let d = scratch("refused");
    let code = d.pair(0).unwrap();
    assert_eq!(d.claim(&code, "x", CODE_TTL).unwrap(), None);
    let code = d.pair(0).unwrap();
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..MISSES {
        assert_eq!(d.claim(wrong, "x", 1).unwrap(), None);
    }
    assert_eq!(d.claim(&code, "x", 1).unwrap(), None);
}

#[test]
fn a_request_waits_for_an_answer_then_pairs_once_or_is_declined() {
    let d = scratch("request");
    let (word, claim) = d.ask("Mozilla/5.0 (iPad)", 0).unwrap().unwrap();
    assert_eq!(word.split(' ').count(), 2);
    assert_eq!(d.collect(&claim, 1).unwrap(), Claim::Waiting);
    let open = d.asking(1).unwrap();
    assert_eq!(
        (open[0].word.as_str(), open[0].label.as_str()),
        (word.as_str(), "iPad")
    );
    let until = ASK_TTL;
    assert_eq!(d.peek(&claim, 1).unwrap(), Peek::Waiting { word, until });
    assert!(!d.answer("deadbeef", true, "iPhone", 1).unwrap());
    assert!(d.answer(&open[0].id, true, "iPhone", 1).unwrap());
    assert_eq!(d.asking(1).unwrap(), []);
    let by = "iPhone".to_owned();
    assert_eq!(d.peek(&claim, 1).unwrap(), Peek::Approved { by });
    assert!(d.rename(&open[0].id, "Kim's iPad").unwrap());
    let Claim::Paired(token) = d.collect(&claim, 2).unwrap() else {
        panic!("not paired");
    };
    let found = d.find(&token, 3).unwrap().unwrap();
    assert_eq!(
        (found.id.as_str(), found.label.as_str()),
        (open[0].id.as_str(), "Kim's iPad")
    );
    assert!(d.rename(&open[0].id, "iPad").unwrap());
    assert_eq!(d.find(&token, 3).unwrap().unwrap().label, "iPad");
    assert!(!d.rename("deadbeef", "x").unwrap());
    assert_eq!(d.collect(&claim, 3).unwrap(), Claim::Gone);
    let disk = fs::read_to_string(&d.path).unwrap();
    assert!(!disk.contains(&claim) && !disk.contains(&token), "{disk}");

    let (_, claim) = d.ask("x", 0).unwrap().unwrap();
    let id = d.asking(0).unwrap()[0].id.clone();
    assert!(d.answer(&id, false, "iPhone", 1).unwrap());
    assert!(!d.answer(&id, true, "iPhone", 1).unwrap(), "answered once");
    assert_eq!(
        d.collect(&claim, 2).unwrap(),
        Claim::Declined("iPhone".into())
    );
    assert_eq!(d.collect(&claim, 2).unwrap(), Claim::Gone);

    let (_, claim) = d.ask("x", 0).unwrap().unwrap();
    assert_eq!(d.asking(ASK_TTL).unwrap(), []);
    assert_eq!(d.collect(&claim, ASK_TTL).unwrap(), Claim::Gone);
    let (_, claim) = d.ask("x", 0).unwrap().unwrap();
    d.cancel(&claim).unwrap();
    assert_eq!(d.collect(&claim, 1).unwrap(), Claim::Gone);
}

#[test]
fn a_full_list_of_waiting_requests_refuses_another_and_keeps_the_first() {
    let d = scratch("asks-full");
    let first = d.ask("x", 0).unwrap().unwrap().1;
    for _ in 1..REQUESTS {
        d.ask("x", 0).unwrap().unwrap();
    }
    assert_eq!(d.ask("x", 1).unwrap(), Err(ASK_TTL / 1000));
    assert_eq!(d.collect(&first, 1).unwrap(), Claim::Waiting);
    // An answered or cancelled request frees its place.
    let id = d.asking(1).unwrap()[0].id.clone();
    assert!(d.answer(&id, false, "iPhone", 1).unwrap());
    let (_, other) = d.ask("x", 1).unwrap().unwrap();
    assert!(d.ask("x", 1).unwrap().is_err());
    d.cancel(&other).unwrap();
    assert!(d.ask("x", 1).unwrap().is_ok());
    assert!(d.ask("x", ASK_TTL).unwrap().is_ok(), "the first ran out");
}

#[test]
fn lookups_parse_an_unchanged_file_once_and_see_the_next_change() {
    let d = scratch("cache");
    let token = d.claim(&d.pair(0).unwrap(), "x", 0).unwrap().unwrap();
    assert!(d.find(&token, 0).unwrap().is_some());

    let disk = fs::OpenOptions::new().write(true).open(&d.path).unwrap();
    let (stamp, len) = (
        disk.metadata().unwrap().modified().unwrap(),
        disk.metadata().unwrap().len(),
    );
    disk.write_all_at(&vec![b' '; usize::try_from(len).unwrap()], 0)
        .unwrap();
    disk.set_modified(stamp).unwrap();
    assert!(
        d.find(&token, 0).unwrap().is_some(),
        "same stamp: not parsed again"
    );
    d.save(&d.load().unwrap()).unwrap();

    let cli = Devices::new(d.path.parent().unwrap());
    let other = cli.claim(&cli.pair(0).unwrap(), "x", 0).unwrap().unwrap();
    assert!(
        d.find(&other, 0).unwrap().is_some(),
        "an added device pairs at once"
    );
    let id = d.find(&token, 0).unwrap().unwrap().id;
    assert!(cli.remove(&id).unwrap());
    assert_eq!(
        d.find(&token, 0).unwrap(),
        None,
        "a revoked device is out at once"
    );
}

#[test]
fn an_unreadable_store_is_an_error_not_unpaired() {
    let d = scratch("unreadable");
    let token = d.claim(&d.pair(0).unwrap(), "x", 0).unwrap().unwrap();
    fs::write(&d.path, b"{ torn").unwrap();
    assert!(d.find(&token, 1).is_err());
}

#[test]
fn parallel_writes_never_share_a_temp_file() {
    let dir = crate::scratch::owned(
        std::env::temp_dir().join(format!("cooee-write-{}", std::process::id())),
    );
    fs::remove_dir_all(&dir).ok();
    let path = dir.join("state.json");
    std::thread::scope(|s| {
        for i in 0..16 {
            let path = &path;
            s.spawn(move || {
                for j in 0..20 {
                    write_private(path, format!("{i}-{j}").as_bytes()).unwrap();
                }
            });
        }
    });
    let last = fs::read_to_string(&path).unwrap();
    assert!(last.split_once('-').is_some(), "{last}");
    let left: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(left, ["state.json"]);
}

#[test]
fn unpairing_a_device_drops_its_passkeys_so_it_cant_sign_back_in() {
    let d = scratch("unpair-keys");
    let code = d.pair(1000).unwrap();
    let token = d
        .claim(&code, "Mozilla/5.0 (iPhone)", 2000)
        .unwrap()
        .unwrap();
    let phone = d.find(&token, 3000).unwrap().unwrap();
    let key = |id: &str, device: &str| Credential {
        id: id.to_owned(),
        key: String::new(),
        label: String::new(),
        device: device.to_owned(),
        created: 0,
        used: 0,
    };
    d.add_passkey(key("phone", &phone.id)).unwrap();
    d.add_passkey(key("mac", "other-device")).unwrap();
    assert!(d.remove(&phone.id).unwrap());
    let left: Vec<String> = d.passkeys().unwrap().into_iter().map(|k| k.id).collect();
    assert_eq!(left, ["mac"]);
    assert!(!d.remove("no-such-device").unwrap());
    assert_eq!(
        d.passkeys().unwrap().len(),
        1,
        "an unknown id drops nothing"
    );
}
