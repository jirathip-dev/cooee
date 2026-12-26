use std::{future::Future, io, sync::Arc, time::Duration};

use tokio::{
    net::{UnixListener, UnixStream},
    sync::Semaphore,
    time::sleep,
};

const FILES_BACK: Duration = Duration::from_secs(1);
const ENFILE: i32 = 23;
const EMFILE: i32 = 24;

pub(crate) async fn each<F>(
    listener: UnixListener,
    room: &Arc<Semaphore>,
    answer: impl Fn(UnixStream) -> F,
) -> io::Result<()>
where
    F: Future<Output = io::Result<()>> + Send + 'static,
{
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
        let answered = answer(from);
        tokio::spawn(async move {
            drop(answered.await);
            drop(kept);
        });
    }
}

pub(crate) async fn outlast(e: io::Error) -> io::Result<()> {
    match e.raw_os_error() {
        Some(ENFILE | EMFILE) => sleep(FILES_BACK).await,
        _ if e.kind() == io::ErrorKind::ConnectionAborted => {}
        _ => return Err(e),
    }
    Ok(())
}
