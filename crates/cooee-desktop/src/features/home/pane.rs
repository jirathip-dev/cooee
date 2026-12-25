use cooee_ffi::models::Seated;
use cooee_proto::Clock;
use cooee_proto::api::{Home, PersonaRow};

use crate::features::home::menu::ChatMenu;
use crate::features::home::state::{Row, Sidebar};

#[derive(Default)]
pub(crate) struct HomePane {
    pub(crate) data: Option<Home>,
    pub(crate) sidebar: Sidebar,
    pub(crate) bots: Vec<Seated>,
    pub(crate) problem: Option<String>,
    pub(crate) menu: Option<ChatMenu>,
}

impl HomePane {
    pub(crate) fn bot(&self, id: &str) -> Option<&PersonaRow> {
        let home = self.data.as_ref()?;
        home.personas.iter().find(|p| p.persona.id == id)
    }

    pub(crate) fn group(&self, thread: &str) -> Option<&Row> {
        self.row(thread).filter(|r| !r.members.is_empty())
    }

    pub(crate) fn row(&self, thread: &str) -> Option<&Row> {
        self.sidebar.rows.iter().find(|r| r.thread == thread)
    }

    pub(crate) fn load(&mut self, home: Home, clock: Clock) {
        self.sidebar = Sidebar::new(&home, clock);
        let bots = home.personas.iter();
        self.bots = bots.map(|p| Seated::of(&home, &p.persona.id)).collect();
        self.data = Some(home);
        self.problem = None;
    }

    pub(crate) fn first_bot(&self) -> Option<String> {
        let pinned = self.sidebar.pinned.first().map(|p| p.id.clone());
        pinned.or_else(|| {
            let home = self.data.as_ref()?;
            home.personas.first().map(|p| p.persona.id.clone())
        })
    }
}
