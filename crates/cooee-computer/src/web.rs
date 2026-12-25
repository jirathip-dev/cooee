mod address;
mod dial;
mod head;
#[cfg(test)]
mod tests;

use std::{io, net::SocketAddrV4, sync::Arc, time::Duration};

use tokio::{
    io::{AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, copy_bidirectional},
    net::UnixListener,
    sync::Semaphore,
    time::{sleep, timeout},
};

pub use address::public;

const HEAD: usize = 64 * 1024;
const PATIENCE: Duration = Duration::from_secs(20);
const LAUNCHD_FILES: usize = 256;
const FILES_EACH: usize = 2;
const AT_ONCE: usize = LAUNCHD_FILES / 2 / FILES_EACH;
const FILES_BACK: Duration = Duration::from_secs(1);
const ENFILE: i32 = 23;
const EMFILE: i32 = 24;

pub(crate) fn room() -> Arc<Semaphore> {
    Arc::new(Semaphore::new(AT_ONCE))
}

/// Lets the bots' computer reach the public web, and nothing else: an HTTP proxy that looks each name up itself; `room` is how many connections it holds at once.
pub async fn serve(listener: UnixListener, room: &Arc<Semaphore>) -> io::Result<()> {
    loop {
        let Ok(kept) = Arc::clone(room).acquire_owned().await else {
            return Ok(());
        };
        let from = match listener.accept().await {
            Ok((from, _)) => from,
            Err(e) => {
                outlast(e).await?;
                continue;
            }
        };
        tokio::spawn(async move {
            drop(answer(from, public).await);
            drop(kept);
        });
    }
}

async fn outlast(e: io::Error) -> io::Result<()> {
    match e.raw_os_error() {
        Some(ENFILE | EMFILE) => sleep(FILES_BACK).await,
        _ if e.kind() == io::ErrorKind::ConnectionAborted => {}
        _ => return Err(e),
    }
    Ok(())
}

async fn answer<S>(mut from: S, may: fn(SocketAddrV4) -> bool) -> io::Result<()>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Ok(read) = timeout(PATIENCE, read_head(&mut from)).await else {
        return Ok(());
    };
    let Some((asked, rest)) = read?.and_then(|(h, rest)| Some((head::read(&h)?, rest))) else {
        return refuse(&mut from, "400 Bad Request", "this is not a web request").await;
    };
    let mut to = match dial::dial(&asked.host, asked.port, may).await {
        Ok(to) => to,
        Err(no) => return refuse(&mut from, no.status(), &no.to_string()).await,
    };
    match &asked.first {
        Some(first) => to.write_all(first).await?,
        None => from.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await?,
    }
    to.write_all(&rest).await?;
    copy_bidirectional(&mut from, &mut to).await.map(drop)
}

async fn read_head(from: &mut (impl AsyncRead + Unpin)) -> io::Result<Option<(Vec<u8>, Vec<u8>)>> {
    let (mut got, mut part) = (Vec::new(), [0; 4096]);
    while got.len() < HEAD {
        let n = from.read(&mut part).await?;
        if n == 0 {
            break;
        }
        got.extend(part.iter().take(n));
        if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = got.split_off(at + 4);
            return Ok(Some((got, rest)));
        }
    }
    Ok(None)
}

async fn refuse(to: &mut (impl AsyncWrite + Unpin), status: &str, why: &str) -> io::Result<()> {
    let body = format!("Cooee: {why}\n");
    let head = format!(
        "HTTP/1.1 {status}\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
        body.len()
    );
    to.write_all(head.as_bytes()).await?;
    to.write_all(body.as_bytes()).await?;
    to.shutdown().await
}
