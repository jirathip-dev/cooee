use super::{
    HubError, Seed, ask, away, events, expire, folders, fresh, grants, host, macs, mail, models,
    proposals, rooms, route, servers, setup, start, surface,
};

pub(super) struct Areas {
    pub(super) ask: ask::State,
    pub(super) away: away::State,
    pub(super) events: events::State,
    pub(super) expire: expire::State,
    pub(super) folders: folders::State,
    pub(super) fresh: fresh::State,
    pub(super) grants: grants::State,
    pub(super) host: host::State,
    pub(super) macs: macs::State,
    pub(super) mail: mail::State,
    pub(super) models: models::State,
    pub(super) proposals: proposals::State,
    pub(super) rooms: rooms::State,
    pub(super) route: route::State,
    pub(super) servers: servers::State,
    pub(super) setup: setup::State,
    pub(super) start: start::State,
    pub(super) surface: surface::State,
}

impl Areas {
    pub(super) fn open(seed: &Seed<'_>) -> Result<Self, HubError> {
        Ok(Self {
            ask: ask::State::default(),
            away: away::State::open(seed),
            events: events::State::default(),
            expire: expire::State::open(seed),
            folders: folders::State::open(seed),
            fresh: fresh::State::open(seed),
            grants: grants::State::open(seed)?,
            host: host::State::default(),
            macs: macs::State::default(),
            mail: mail::State::default(),
            models: models::State::open(seed),
            proposals: proposals::State::default(),
            rooms: rooms::State::default(),
            route: route::State::default(),
            servers: servers::State::default(),
            setup: setup::State::default(),
            start: start::State::default(),
            surface: surface::State::default(),
        })
    }
}
