pub(crate) mod connect;
mod view;

use cooee_ffi::models::{DeviceInfo, PairAskInfo, PairCodeInfo, PasskeyInfo};

#[derive(Default)]
pub(crate) struct Devices {
    paired: Vec<DeviceInfo>,
    asks: Vec<PairAskInfo>,
    keys: Vec<PasskeyInfo>,
    code: Option<PairCodeInfo>,
}
