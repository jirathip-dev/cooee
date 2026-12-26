#[cfg(test)]
mod tests;

use std::{io, process, process::Stdio, sync::Arc, time::Duration};

use serde_json::json;
use tokio::{
    io::{
        AsyncBufRead, AsyncBufReadExt as _, AsyncRead, AsyncReadExt as _, AsyncWrite,
        AsyncWriteExt as _, BufReader, copy, sink, split,
    },
    net::UnixListener,
    process::Command,
    sync::Semaphore,
    time::timeout,
};

use crate::guests::each;

const PATIENCE: Duration = Duration::from_secs(20);
const GOODBYE: Duration = Duration::from_secs(10);
const LINE: u64 = 1024;
const WORD: usize = 200;
const AT_ONCE: usize = 256;
const LOBBY: usize = 32;
const FULL: &str = "the bots' computer has too many tools open: try again in a minute";
const UNOPENED: &str = "cooee on the Mac couldn't start this tool server: try again in a minute";

/// What a bot on the computer asks for: the tool server `server` for its chat, and that chat's token.
#[derive(Debug, PartialEq, Eq)]
pub struct Ask {
    pub server: String,
    pub chat: String,
    pub token: String,
}

/// Makes the program on this Mac that answers an [`Ask`]; it checks the token itself.
pub type Open = Arc<dyn Fn(&Ask) -> process::Command + Send + Sync>;

impl Ask {
    fn read(line: &str) -> Option<Self> {
        let mut words = line.split(' ');
        let mut next = || {
            let word = words.next()?;
            let plain = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
            let fits = word.len() <= WORD && !word.starts_with('-');
            (!word.is_empty() && fits && word.bytes().all(plain)).then(|| word.to_owned())
        };
        let (server, chat, token) = (next()?, next()?, next()?);
        words.next().is_none().then_some(Self {
            server,
            chat,
            token,
        })
    }
}

pub(crate) struct Room {
    door: Arc<Semaphore>,
    tools: Arc<Semaphore>,
}

impl Room {
    pub(crate) fn of(tools: usize) -> Self {
        Self {
            door: Arc::new(Semaphore::new(tools + LOBBY)),
            tools: Arc::new(Semaphore::new(tools)),
        }
    }
}

pub(crate) fn room() -> Room {
    Room::of(AT_ONCE)
}

pub(crate) async fn serve(listener: UnixListener, room: &Room, open: &Open) -> io::Result<()> {
    each(listener, &room.door, |from| {
        through(from, Arc::clone(&room.tools), Arc::clone(open))
    })
    .await
}

async fn through<S>(from: S, room: Arc<Semaphore>, open: Open) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite,
{
    let (asks, mut answers) = split(from);
    let mut asks = BufReader::new(asks);
    let Ok(ask) = timeout(PATIENCE, first(&mut asks)).await else {
        return Ok(());
    };
    let Some(ask) = ask? else {
        return Ok(());
    };
    let Ok(_kept) = room.try_acquire() else {
        return refuse(asks, answers, FULL).await;
    };
    let child = Command::from(open(&ask))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn();
    let Ok(mut child) = child else {
        return refuse(asks, answers, UNOPENED).await;
    };
    let ends = child.stdin.take().zip(child.stdout.take());
    let (mut to, mut said) = ends.ok_or_else(|| io::Error::other("no pipes"))?;
    let hung_up = tokio::select! {
        _ = copy(&mut asks, &mut to) => true,
        _ = copy(&mut said, &mut answers) => false,
    };
    drop(to);
    if hung_up {
        drop(timeout(GOODBYE, copy(&mut said, &mut answers)).await);
    }
    answers.shutdown().await.ok();
    if timeout(GOODBYE, child.wait()).await.is_err() {
        child.kill().await?;
    }
    Ok(())
}

async fn refuse(
    mut asks: impl AsyncRead + Unpin,
    mut answers: impl AsyncWrite + Unpin,
    why: &str,
) -> io::Result<()> {
    let line = format!("{}\n", json!({ "refused": why }));
    answers.write_all(line.as_bytes()).await?;
    answers.shutdown().await?;
    drop(timeout(GOODBYE, copy(&mut asks, &mut sink())).await);
    Ok(())
}

async fn first(from: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<Ask>> {
    let mut line = Vec::new();
    from.take(LINE).read_until(b'\n', &mut line).await?;
    let line = line.strip_suffix(b"\n");
    Ok(line.and_then(|l| Ask::read(std::str::from_utf8(l).ok()?)))
}
