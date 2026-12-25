use std::io;

use super::{Credential, Device, Devices, Request, hex, label, same};
use crate::{random, sha256};

impl Devices {
    /// Every passkey, oldest first.
    pub fn passkeys(&self) -> io::Result<Vec<Credential>> {
        Ok(self.load()?.passkeys)
    }

    pub(crate) fn add_passkey(&self, key: Credential) -> io::Result<()> {
        self.change(|f| {
            f.passkeys.retain(|k| k.id != key.id);
            f.passkeys.push(key);
            Ok(())
        })
    }

    pub(crate) fn used_passkey(&self, id: &str, now: u64) -> io::Result<()> {
        self.change(|f| {
            for k in f.passkeys.iter_mut().filter(|k| k.id == id) {
                k.used = now;
            }
            Ok(())
        })
    }

    /// Removes passkey `id`; whether there was one.
    pub fn remove_passkey(&self, id: &str) -> io::Result<bool> {
        self.change(|f| {
            let n = f.passkeys.len();
            f.passkeys.retain(|k| k.id != id);
            Ok(f.passkeys.len() < n)
        })
    }

    /// Pairs the browser behind `agent` after a sign-in with `passkey`, which is then its: its new token.
    pub fn restore(&self, agent: &str, passkey: &str, now: u64) -> io::Result<String> {
        let token = hex(&random(32)?);
        self.change(|f| {
            let id = f.add(&token, None, label(agent), now).id.clone();
            for k in f.passkeys.iter_mut().filter(|k| k.id == passkey) {
                k.device.clone_from(&id);
            }
            Ok(token.clone())
        })
    }

    /// Renames device `id`, or the approved request `id` the device it becomes then takes; whether there was one.
    pub fn rename(&self, id: &str, to: &str) -> io::Result<bool> {
        self.change(|f| {
            let approved =
                |r: &&mut Request| matches!(r.answer, Some((true, _))) && r.claim[..8] == *id;
            let label = match f.devices.iter_mut().find(|d| d.id == id) {
                Some(d) => Some(&mut d.label),
                None => f.asks.iter_mut().find(approved).map(|r| &mut r.label),
            };
            Ok(label.map(|l| to.clone_into(l)).is_some())
        })
    }

    /// The paired device whose token this is (`None`: no such device); its `used` is updated at most hourly.
    pub fn find(&self, token: &str, now: u64) -> io::Result<Option<Device>> {
        let hash = sha256(token.as_bytes());
        let found = self
            .load()?
            .devices
            .into_iter()
            .find(|d| same(&d.hash, &hash));
        let Some(device) = found else {
            return Ok(None);
        };
        if device.used + 3_600_000 <= now {
            self.change(|f| {
                for d in f.devices.iter_mut().filter(|d| d.hash == hash) {
                    d.used = now;
                }
                Ok(())
            })
            .ok();
        }
        Ok(Some(device))
    }

    /// Every paired device, oldest first.
    pub fn list(&self) -> io::Result<Vec<Device>> {
        Ok(self.load()?.devices)
    }

    /// Whether `device` is still paired, with the token it had.
    pub fn paired(&self, device: &Device) -> io::Result<bool> {
        let all = self.load()?.devices;
        Ok(all
            .iter()
            .any(|d| d.id == device.id && d.hash == device.hash))
    }

    /// Unpairs device `id`, and drops the passkeys that are its so they can't sign it back in; whether there was one.
    pub fn remove(&self, id: &str) -> io::Result<bool> {
        self.change(|f| {
            let n = f.devices.len();
            f.devices.retain(|d| d.id != id);
            let gone = f.devices.len() < n;
            if gone {
                f.passkeys.retain(|k| k.device != id);
            }
            Ok(gone)
        })
    }
}
