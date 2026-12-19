use std::{io, sync::PoisonError, time::UNIX_EPOCH};

use cooee_core::Devices;

use super::{Note, Push, Sub, subs::LOCK};
use crate::net::post_all;

impl Push {
    pub(super) fn deliver(&self, to: Option<&str>, note: &Note) -> io::Result<Vec<String>> {
        let paired: Vec<String> = Devices::new(&self.data)
            .list()?
            .into_iter()
            .map(|d| d.id)
            .collect();
        let all = self.load();
        let (live, mut gone): (Vec<Sub>, Vec<Sub>) =
            all.into_iter().partition(|s| paired.contains(&s.device));
        let (apns, mut log) = (self.apns_key(), Vec::new());
        let (mut subs, mut posts) = (Vec::new(), Vec::new());
        for s in live.iter().filter(|s| to.is_none_or(|d| d == s.device)) {
            match &apns {
                Ok((a, k)) => {
                    subs.push(s);
                    posts.push(self.apns_post(a, k, s, note));
                }
                Err(why) => log.push(format!(" to device {}: {why}", s.device)),
            }
        }
        for (s, r) in subs
            .into_iter()
            .zip(post_all(&posts, 10).map_err(io::Error::other)?)
        {
            match r.map(|r| (r.status, r.body.trim().to_owned())) {
                Ok((200..=299, _)) => {}
                Ok((404 | 410, _)) => gone.push(s.clone()),
                Ok((_, why)) if why.contains("BadDeviceToken") => gone.push(s.clone()),
                Ok((code, why)) => log.push(format!(" to device {}: HTTP {code} {why}", s.device)),
                Err(e) => log.push(format!(" to device {}: {e}", s.device)),
            }
        }
        if !gone.is_empty() {
            let _g = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
            let mut all = self.load();
            all.retain(|s| !gone.contains(s));
            self.store(&all)?;
        }
        Ok(log)
    }
}

pub(super) fn now() -> u64 {
    cooee_core::clock::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(super) mod tests {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
        sync::{Arc, mpsc},
        thread,
    };

    use cooee_core::write_private;

    use super::*;
    use crate::push::{
        apns::tests::{apns, fake_apns, p8, paired},
        crypto::tests::new_key,
        key::tests::dir,
        note::tests::test_note,
    };

    pub(in crate::push) fn serve(
        answer: impl Fn() -> u16 + Send + Sync + 'static,
    ) -> (String, mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = mpsc::channel();
        let answer = Arc::new(answer);
        thread::spawn(move || {
            for c in l.incoming() {
                let (tx, answer, mut c) = (tx.clone(), Arc::clone(&answer), c.unwrap());
                thread::spawn(move || {
                    let mut r = BufReader::new(c.try_clone().unwrap());
                    let (mut len, mut line) = (0, String::new());
                    while r.read_line(&mut line).unwrap() > 2 {
                        let l = line.to_ascii_lowercase();
                        if let Some(n) = l.strip_prefix("content-length: ") {
                            len = n.trim().parse().unwrap();
                        }
                        line.clear();
                    }
                    let mut body = vec![0; len];
                    r.read_exact(&mut body).unwrap();
                    tx.send(String::from_utf8_lossy(&body).into_owned()).ok();
                    let head = format!("HTTP/1.1 {} X\r\ncontent-length: 0\r\n\r\n", answer());
                    c.write_all(head.as_bytes()).ok();
                });
            }
        });
        (url, rx)
    }

    #[test]
    fn a_push_to_one_device_reaches_only_its_token() {
        let dir = dir("to");
        let ids = paired(&dir, 2);
        let (url, got) = fake_apns(|_| (200, ""));
        write_private(&dir.join("apns.p8"), p8(&new_key()).as_bytes()).unwrap();
        let push = Push::new(&dir).with_apns(Some(apns(&url)));
        let tok = |c: &str| c.repeat(32);
        push.register_apns(&ids[0], &tok("a"), None).unwrap();
        push.register_apns(&ids[1], &tok("b"), None).unwrap();
        assert_eq!(
            push.deliver(Some(&ids[1]), &test_note()).unwrap(),
            Vec::<String>::new()
        );
        let paths: Vec<String> = got
            .try_iter()
            .map(|(h, _)| h.split_whitespace().nth(1).unwrap().to_owned())
            .collect();
        assert_eq!(paths, [format!("/3/device/{}", tok("b"))]);

        assert!(
            !push.unsubscribe(&ids[1], &tok("a")).unwrap(),
            "not this device's"
        );
        assert!(push.unsubscribe(&ids[0], &tok("a")).unwrap());
        assert_eq!(push.endpoints(&ids[0]), Vec::<String>::new());
        assert_eq!(push.endpoints(&ids[1]), [tok("b")]);
    }
}
