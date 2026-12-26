use std::{
    path::PathBuf,
    sync::{Arc, OnceLock, Weak},
};

use cooee_core::{
    Body, Thread,
    logins::Logins,
    mail::Inbox,
    routines::{
        Mark, Went, Who,
        runtime::{Alert, Approved, Host, Launch, Picked},
    },
};

use super::{Hub, HubError, Recipe, away, now};
use crate::{
    push::{Category, Level, Note},
    recipe::{profiles, recipe, refused},
};

#[derive(Default)]
pub(super) struct State {
    logins: OnceLock<Arc<Logins>>,
}

#[expect(clippy::needless_pass_by_value, reason = "it maps a Result's error")]
fn text(e: HubError) -> String {
    e.to_string()
}

impl Hub {
    /// Launches background runs, routines' new threads and room members' seats through `logins` (once): until then, those starts are refused and a run's cheapest model is its agent's default.
    pub fn launch_with(&self, logins: Arc<Logins>) {
        let seats = Arc::clone(&logins);
        self.set_starter(Box::new(move |hub, persona| {
            let empty = (String::new(), String::new());
            let list = profiles((&hub.data, hub.config_dir()));
            recipe(
                &seats,
                (&hub.data, hub.config_dir(), &list, &hub.mcp()?),
                ("", None, persona),
                PathBuf::new(),
                (empty, false),
            )
        }));
        self.areas.host.logins.set(logins).ok();
    }

    /// The providers' sign-ins the hub launches through, once [`Hub::launch_with`] set them.
    #[must_use]
    pub fn logins(&self) -> Option<&Arc<Logins>> {
        self.areas.host.logins.get()
    }

    #[must_use]
    pub fn shed(&self) -> &cooee_core::Shed {
        &self.shed
    }

    /// How a routine's `new_thread` run starts as `who`: its agent, the agent's name, its folder and its recipe.
    pub fn starts(&self, who: &Who) -> Result<(String, String, PathBuf, Recipe), HubError> {
        let logins = self.logins().ok_or_else(|| refused("no sign-ins yet"))?;
        let list = profiles((&self.data, self.config_dir()));
        let bot = list.iter().find(|a| a.id == who.profile);
        let there = bot.and_then(away::folder);
        let folder = Some(&who.folder).filter(|f| there.as_ref() != Some(f));
        let folder = folder.cloned().unwrap_or_default();
        let unplaced = self.unplaced(&folder);
        let (agent, folder, mut recipe) = recipe(
            logins,
            (&self.data, self.config_dir(), &list, &self.mcp()?),
            (&who.agent, Some(&who.account), &who.profile),
            folder,
            ((who.model.clone(), who.effort.clone()), false),
        )?;
        if unplaced {
            recipe.away = there;
        }
        let name = logins.provider_name(&agent);
        Ok((agent, name, folder, recipe))
    }

    fn me(&self) -> Result<Arc<Self>, HubError> {
        let me = self.areas.route.me.get().and_then(Weak::upgrade);
        me.ok_or_else(|| refused("the hub is stopping"))
    }

    fn launch(&self, who: &Who, l: Launch<'_>) -> Result<String, HubError> {
        let (agent, name, folder, mut recipe) = self.starts(who)?;
        if let Some(policy) = l.policy {
            recipe.launch.policy = Some(policy.to_owned());
        }
        let recipe = Recipe {
            routine: Some(l.routine.clone()),
            ..recipe
        };
        let me = self.me()?;
        me.create_later((&agent, &name), &folder, (l.text, l.key, &[]), recipe)
    }

    fn has_unseen(&self, id: &str) -> bool {
        self.list().iter().any(|t| t.id == id && t.unseen > 0)
    }
}

impl Host for Hub {
    fn token_of(&self, thread: &str, token: &str) -> Result<Thread, String> {
        Self::token_of(self, thread, token).map_err(text)
    }

    fn inbox(&self, persona: &str) -> Option<Inbox> {
        self.persona(persona).mail
    }

    fn say(&self, thread: &str, body: Body) -> Result<(), String> {
        Self::say(self, thread, body).map(drop).map_err(text)
    }

    fn propose_later(
        &self,
        thread: &str,
        what: (String, String),
        then: Approved,
    ) -> Result<(), String> {
        Self::propose_later(self, thread, what, then)
            .map(drop)
            .map_err(text)
    }

    fn ask_keep(&self, thread: &str, what: String, then: Picked) -> Result<(), String> {
        Self::ask_keep(self, thread, what, then)
            .map(drop)
            .map_err(text)
    }

    fn thread(&self, id: &str) -> Result<Thread, String> {
        Self::thread(self, id).map(|(t, _)| t).map_err(text)
    }

    fn unseen(&self, id: &str) -> bool {
        self.has_unseen(id)
    }

    fn went(&self, thread: &str, key: &str) -> Went {
        Self::went(self, thread, key, now())
    }

    fn news(&self, persona: &str, since: (u64, bool)) -> Result<Option<(String, u64)>, String> {
        Self::news(self, persona, since).map_err(text)
    }

    fn queue_as(&self, thread: &str, text: (&str, &str), routine: &Mark) -> Result<(), String> {
        let mark = (Some(routine.clone()), None);
        Self::queue_as(self, thread, text, &[], mark)
            .map(drop)
            .map_err(self::text)
    }

    fn start(&self, who: &Who, launch: Launch<'_>) -> Result<String, String> {
        self.launch(who, launch).map_err(text)
    }

    fn cheapest(&self, agent: &str) -> (String, String) {
        self.logins()
            .map_or_else(Default::default, |l| l.cheapest(agent))
    }

    fn alert(&self, a: &Alert) {
        let note = Note {
            title: a.title.clone(),
            body: a.body.clone(),
            tag: a.tag.clone(),
            url: a.url.clone(),
            item: a.item,
            category: Category::Open,
            level: Level::Passive,
            ask: None,
        };
        let thread = note.thread().and_then(|id| Self::thread(self, id).ok());
        if !thread.is_some_and(|(t, _)| t.muted_at(now())) {
            self.tell("", &note, false);
        }
    }

    fn get(&self, url: &str, headers: &[String]) -> Result<(u16, String), String> {
        let r = crate::net::fetch("GET", url, headers, None)?;
        Ok((r.status, r.body))
    }
}

#[cfg(test)]
mod tests {
    use cooee_core::routines::runtime::Host;

    use super::super::tests::{hub, scratch, seed};

    #[test]
    fn the_host_reads_a_thread_and_its_unseen_items() {
        let dir = scratch("host");
        let line = r#"{"id":1,"at":1,"seq":1,"kind":"agent","text":"hi","stop_reason":"end_turn"}"#;
        seed(&dir, "a", &format!("{line}\n"));
        let hub = hub(&dir);
        assert_eq!(Host::thread(&*hub, "a").unwrap().id, "a");
        assert!(Host::unseen(&*hub, "a"));
        assert!(Host::thread(&*hub, "b").is_err());
        assert_eq!(
            Host::cheapest(&*hub, "fake"),
            (String::new(), String::new())
        );
        let who = cooee_core::routines::Who::default();
        let mark = cooee_core::routines::Mark {
            id: "r-1".to_owned(),
            name: "nightly".to_owned(),
        };
        let launch = cooee_core::routines::runtime::Launch {
            text: "go",
            key: "k",
            routine: &mark,
            policy: None,
        };
        assert!(Host::start(&*hub, &who, launch).is_err(), "no sign-ins yet");
    }
}
