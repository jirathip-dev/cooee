use crate::features::bot::panel::BotPanel;
use crate::features::connectors::Connectors;
use crate::features::devices::Devices;
use crate::features::signins::state::SignIns;

#[derive(Default)]
pub(crate) struct Parts {
    pub(crate) connectors: Connectors,
    pub(crate) devices: Devices,
    pub(crate) panel: BotPanel,
    pub(crate) signins: SignIns,
}
