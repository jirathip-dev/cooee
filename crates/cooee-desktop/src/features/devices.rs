pub(crate) mod connect;
pub(crate) mod passkey;
mod proofs;
mod view;

use std::io;

use cooee_ffi::models::{DeviceInfo, PairAskInfo, PairCodeInfo, PasskeyInfo};

use crate::app::Desk;
use crate::features::settings::Page;

pub(crate) static PAGE: Page = Page {
    name: "Devices",
    glyph: "phone",
    load: Desk::load_devices,
    view: Desk::devices_page,
};

#[derive(Default)]
pub(crate) struct Devices {
    paired: Vec<DeviceInfo>,
    asks: Vec<PairAskInfo>,
    keys: Vec<PasskeyInfo>,
    code: Option<PairCodeInfo>,
    own: Option<String>,
    own_known: bool,
    own_problem: Option<String>,
    proving: bool,
    ask_problem: Option<String>,
    key_problem: Option<String>,
}

impl Devices {
    fn is_own(&self, key: &PasskeyInfo) -> bool {
        self.own.as_ref() == Some(&key.id)
    }

    fn offers_passkey(&self) -> bool {
        self.own_known && !self.keys.iter().any(|k| self.is_own(k))
    }

    fn read_own(&mut self, read: io::Result<Option<String>>) {
        self.own_known = read.is_ok();
        self.own_problem = None;
        match read {
            Ok(own) => self.own = own,
            Err(e) => {
                self.own_problem = Some(format!("Couldn’t read this Mac’s passkey. {e}"));
            }
        }
    }

    fn prove(&mut self) -> bool {
        self.ask_problem = None;
        self.key_problem = None;
        !std::mem::replace(&mut self.proving, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str) -> PasskeyInfo {
        PasskeyInfo {
            id: id.into(),
            label: "Mac".into(),
            created: 1,
            used: 0,
            mine: true,
        }
    }

    #[test]
    fn a_mac_whose_own_key_the_server_lacks_is_offered_one() {
        let mut devices = Devices::default();
        assert!(!devices.offers_passkey(), "nothing is known yet");
        devices.read_own(Ok(None));
        assert!(devices.offers_passkey());
        devices.keys = vec![key("lost")];
        devices.read_own(Ok(Some("mine".into())));
        assert!(devices.offers_passkey(), "another key of this Mac's");
        devices.keys.push(key("mine"));
        assert!(!devices.offers_passkey());
    }

    #[test]
    fn a_key_that_cannot_be_read_is_not_a_missing_one_until_a_later_read_says_so() {
        let locked = || Err(io::Error::other("The keychain is locked."));
        let mut devices = Devices::default();
        devices.read_own(locked());
        assert!(!devices.offers_passkey(), "one may be there");
        let said = "Couldn’t read this Mac’s passkey. The keychain is locked.";
        assert_eq!(devices.own_problem.as_deref(), Some(said));
        assert!(devices.prove());
        assert_eq!(devices.own_problem.as_deref(), Some(said), "it still can't");
        devices.read_own(Ok(None));
        assert_eq!(devices.own_problem, None);
        assert!(devices.offers_passkey());
        devices.keys = vec![key("mine")];
        devices.read_own(Ok(Some("mine".into())));
        devices.key_problem = Some("You cancelled.".into());
        devices.read_own(locked());
        assert!(devices.is_own(&devices.keys[0]), "it was read before");
        devices.keys.clear();
        assert!(!devices.offers_passkey());
        devices.read_own(Ok(Some("mine".into())));
        assert_eq!(devices.key_problem.as_deref(), Some("You cancelled."));
        assert!(devices.own_problem.is_none() && devices.offers_passkey());
    }

    #[test]
    fn touch_id_is_asked_for_one_thing_at_a_time() {
        let mut devices = Devices {
            key_problem: Some("You cancelled.".into()),
            ..Devices::default()
        };
        assert!(devices.prove() && !devices.prove());
        assert_eq!(devices.key_problem, None);
    }
}
