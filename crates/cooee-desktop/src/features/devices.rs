pub(crate) mod connect;
mod view;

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
}
