use std::{io, pin::Pin, sync::Arc, thread, time::Duration};

use cooee_core::{Device, Devices, devices::Stamp, pairing::Pairing};
use futures_util::{Stream, StreamExt, stream};
use tokio::sync::watch;

#[cfg(test)]
mod tests;

const SWEEP: Duration = Duration::from_secs(1);

pub(crate) struct Revoked {
    devices: Devices,
    pairing: Arc<Pairing>,
    seen: watch::Sender<Option<Stamp>>,
}

struct Open<T> {
    revoked: Arc<Revoked>,
    device: Device,
    seen: watch::Receiver<Option<Stamp>>,
    events: Pin<Box<dyn Stream<Item = T> + Send>>,
    last: Option<T>,
}

impl Revoked {
    fn new(devices: Devices, pairing: Arc<Pairing>) -> Arc<Self> {
        Arc::new(Self {
            devices,
            pairing,
            seen: watch::Sender::new(None),
        })
    }

    pub(crate) fn watched(devices: Devices, pairing: Arc<Pairing>) -> Arc<Self> {
        let revoked = Self::new(devices, pairing);
        let watched = Arc::downgrade(&revoked);
        thread::spawn(move || {
            let mut failing = false;
            while let Some(revoked) = watched.upgrade() {
                let swept = revoked.sweep();
                drop(revoked);
                if let Err(e) = &swept
                    && !failing
                {
                    cooee_core::note!("cooee: devices: {e}");
                }
                failing = swept.is_err();
                cooee_core::clock::sleep(SWEEP);
            }
        });
        revoked
    }

    pub(crate) fn sweep(&self) -> io::Result<()> {
        let stamp = self.devices.stamp()?;
        if *self.seen.borrow() == stamp {
            return Ok(());
        }
        self.pairing.lock_unpaired(&self.devices.list()?);
        self.seen.send_replace(stamp);
        Ok(())
    }

    fn holds(&self, device: &Device) -> bool {
        self.devices.paired(device).unwrap_or(false)
    }

    pub(crate) fn until<T: Send + 'static, S: Stream<Item = T> + Send + 'static>(
        self: &Arc<Self>,
        device: Device,
        events: S,
        last: Option<T>,
    ) -> impl Stream<Item = T> + Send + use<T, S> {
        let mut seen = self.seen.subscribe();
        seen.mark_changed();
        let open = Open {
            revoked: Arc::clone(self),
            device,
            seen,
            events: events.boxed(),
            last,
        };
        stream::unfold(Some(open), |open| async move { open?.next().await })
    }
}

impl<T> Open<T> {
    async fn next(mut self) -> Option<(T, Option<Self>)> {
        loop {
            tokio::select! {
                biased;
                Ok(()) = self.seen.changed() => if !self.revoked.holds(&self.device) {
                    return self.last.map(|last| (last, None));
                },
                event = self.events.next() => {
                    let event = event?;
                    if !self.revoked.holds(&self.device) {
                        return self.last.map(|last| (last, None));
                    }
                    return Some((event, Some(self)));
                }
            }
        }
    }
}
