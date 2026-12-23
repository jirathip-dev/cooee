//! Pairing by code and by request: open a code, claim it, ask with a check word, answer, collect, peek and cancel.

use std::io;

use super::{
    ASK_TTL, Asking, CODE_TTL, Claim, Devices, MISSES, Peek, REQUESTS, Request, WORDS, hex, label,
    same, six,
};
use crate::{random, sha256};

impl Devices {
    /// Opens a new pairing code (replacing any open one), good for 10 minutes.
    pub fn pair(&self, now: u64) -> io::Result<String> {
        let code = six()?;
        self.change(|f| {
            f.code = Some((sha256(code.as_bytes()), now));
            f.misses = 0;
            Ok(())
        })?;
        Ok(code)
    }

    /// Pairs the browser that entered `code` (once): its new token, or `None` for a wrong or expired code.
    pub fn claim(&self, code: &str, agent: &str, now: u64) -> io::Result<Option<String>> {
        let token = hex(&random(32)?);
        self.change(|f| {
            let Some((hash, at)) = f.code.clone() else {
                return Ok(None);
            };
            if at + CODE_TTL <= now || !same(&hash, &sha256(code.trim().as_bytes())) {
                f.misses += 1;
                if f.misses >= MISSES || at + CODE_TTL <= now {
                    f.code = None;
                }
                return Ok(None);
            }
            f.code = None;
            f.add(&token, None, label(agent), now);
            Ok(Some(token.clone()))
        })
    }

    /// Whether a pairing code is open (made and not yet used, run out or dropped).
    pub fn code_open(&self, now: u64) -> io::Result<bool> {
        Ok(self.load()?.code.is_some_and(|(_, at)| at + CODE_TTL > now))
    }

    /// A new device's request to pair, good for 5 minutes: the check word it shows and the claim it collects its token
    /// with, or, while as many requests as are kept still wait for an answer, the seconds until the oldest runs out (a
    /// flood never pushes out a waiting request; declining or cancelling one frees its place among those kept, not
    /// the asking address's own count in [`crate::pairing::Pairing::may_ask`]).
    pub fn ask(&self, agent: &str, now: u64) -> io::Result<Result<(String, String), u64>> {
        let ([b0, b1], claim) = (random(2)?.try_into().unwrap_or_default(), hex(&random(32)?));
        let [w0, w1] = WORDS;
        let pick =
            |w: [&'static str; 16], b: u8| w.get(usize::from(b % 16)).copied().unwrap_or_default();
        let word = format!("{} {}", pick(w0, b0), pick(w1, b1));
        Ok(self
            .change(|f| {
                f.expire(now);
                let waiting = f.asks.iter().filter(|r| r.answer.is_none());
                if let Some(first) = waiting.clone().map(|r| r.at).min()
                    && waiting.count() >= REQUESTS
                {
                    return Ok(Err((first + ASK_TTL - now).div_ceil(1000).max(1)));
                }
                f.asks.push(Request {
                    claim: sha256(claim.as_bytes()),
                    word: word.clone(),
                    label: label(agent).to_owned(),
                    at: now,
                    answer: None,
                });
                Ok(Ok(()))
            })?
            .map(|()| (word, claim)))
    }

    /// The requests still waiting for an answer, oldest first.
    pub fn asking(&self, now: u64) -> io::Result<Vec<Asking>> {
        let mut f = self.load()?;
        f.expire(now);
        let open = f.asks.into_iter().filter(|r| r.answer.is_none());
        Ok(open
            .map(|r| Asking {
                id: r.claim[..8].to_owned(),
                word: r.word,
                label: r.label,
                at: r.at,
            })
            .collect())
    }

    /// Approves (`yes`) or declines the waiting request `id` on device `by`; whether there was one.
    pub fn answer(&self, id: &str, yes: bool, by: &str, now: u64) -> io::Result<bool> {
        self.change(|f| {
            f.expire(now);
            let found = f
                .asks
                .iter_mut()
                .find(|r| r.answer.is_none() && r.claim.starts_with(id) && id.len() == 8);
            Ok(found
                .map(|r| r.answer = Some((yes, by.to_owned())))
                .is_some())
        })
    }

    /// The new device's claim: its token once approved (once), else whether it waits or was declined.
    pub fn collect(&self, claim: &str, now: u64) -> io::Result<Claim> {
        let (hash, token) = (sha256(claim.as_bytes()), hex(&random(32)?));
        self.change(|f| {
            f.expire(now);
            let Some(i) = f.asks.iter().position(|r| same(&r.claim, &hash)) else {
                return Ok(Claim::Gone);
            };
            match f.asks.get(i).and_then(|r| r.answer.clone()) {
                None => Ok(Claim::Waiting),
                Some((false, by)) => {
                    f.asks.remove(i);
                    Ok(Claim::Declined(by))
                }
                Some((true, by)) => {
                    let r = f.asks.remove(i);
                    f.add(&token, Some(r.claim[..8].to_owned()), &r.label, now)
                        .by = by;
                    Ok(Claim::Paired(token.clone()))
                }
            }
        })
    }

    /// The new device's request, read without collecting it; errors when the file can't be read.
    #[expect(clippy::missing_errors_doc, reason = "one doc line names the error")]
    pub fn peek(&self, claim: &str, now: u64) -> io::Result<Peek> {
        let (hash, mut asks) = (sha256(claim.as_bytes()), self.load()?.asks.into_iter());
        let found = asks.find(|r| same(&r.claim, &hash) && r.at + ASK_TTL > now);
        Ok(found.map_or(Peek::Gone, |r| match r.answer {
            None => Peek::Waiting {
                word: r.word,
                until: r.at + ASK_TTL,
            },
            Some((true, by)) => Peek::Approved { by },
            Some((false, by)) => Peek::Declined { by },
        }))
    }

    /// Drops the new device's request.
    pub fn cancel(&self, claim: &str) -> io::Result<()> {
        let hash = sha256(claim.as_bytes());
        self.change(|f| {
            f.asks.retain(|r| !same(&r.claim, &hash));
            Ok(())
        })
    }
}
