use std::path::{Path, PathBuf};

use cooee_core::{
    agents::{self, Agent},
    logins::Logins,
    mcp::Server,
};

use crate::{Hub, HubError, Recipe};

/// The data folder, and the config folder (none: no config file).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data(pub PathBuf, pub Option<PathBuf>);

/// `e` as a refusal.
pub fn refused(e: impl std::fmt::Display) -> HubError {
    HubError::Refused(e.to_string())
}

/// The personas of config folder `config`, with their state in `data`.
#[must_use]
pub fn profiles((data, config): (&Path, Option<&Path>)) -> Vec<Agent> {
    agents::list(config, data)
}

/// What `agent` (on `account`), or persona `id` of `list`, launches with in `folder` (a persona's own work folder wins), its model and effort `picked` (empty: the persona's); `setup` makes it a setup chat (#270).
pub fn recipe(
    logins: &Logins,
    (data, config, list, registry): (&Path, Option<&Path>, &[Agent], &[Server]),
    (agent, account, id): (&str, Option<&str>, &str),
    folder: PathBuf,
    (mut picked, setup): ((String, String), bool),
) -> Result<(String, PathBuf, Recipe), HubError> {
    let asked = !matches!(folder.to_str(), Some("" | "scratch"));
    let (agent, folder, mut recipe) = if id.is_empty() {
        let (account, launch) = logins.home(agent, account);
        let recipe = Recipe {
            account,
            launch,
            ..Recipe::default()
        };
        (agent.to_owned(), folder, recipe)
    } else {
        let a = list.iter().find(|a| a.id == id);
        let a = a.ok_or_else(|| refused(format!("no profile {id}")))?;
        for (pick, default) in [(&mut picked.0, &a.model), (&mut picked.1, &a.effort)] {
            if pick.is_empty() {
                pick.clone_from(default);
            }
        }
        let recipe = Recipe {
            mcp: a.connectors().map(|k| k.server.clone()).collect(),
            away: crate::hub::folder_away(a).filter(|_| !asked),
            ..crate::hub::persona(logins, a, account, (data, config, registry))?
        };
        (a.agent.clone(), a.work_folder().unwrap_or(folder), recipe)
    };
    logins.ready(&agent, Some(&recipe.account))?;
    recipe.launch.effort = logins.effort(&agent, &picked.1)?;
    (recipe.model, recipe.effort) = picked;
    if setup {
        if id.is_empty() {
            return Err(refused("a setup chat needs one of your own personas"));
        }
        if !recipe.instructions.is_empty() {
            recipe.instructions.push_str("\n\n");
        }
        recipe.instructions.push_str(agents::SETUP);
        recipe.setup = true;
    }
    Ok((agent, folder, recipe))
}

/// What thread `id`'s agent starts again with, and that agent.
pub fn again(
    hub: &Hub,
    logins: &Logins,
    (data, config): (&Path, Option<&Path>),
    id: &str,
) -> Result<(Recipe, String), HubError> {
    let (t, _) = hub.thread(id)?;
    let list = profiles((data, config));
    let (_, _, recipe) = recipe(
        logins,
        (data, config, &list, &hub.mcp()?),
        (&t.agent, Some(&t.account), &t.profile),
        PathBuf::new(),
        ((t.model, t.effort), t.setup),
    )?;
    Ok((recipe, t.agent))
}

/// What thread `id` launches with on fallback `seat` (#1126): its persona on the seat's agent and account.
pub fn seated(
    hub: &Hub,
    logins: &Logins,
    (data, config): (&Path, Option<&Path>),
    id: &str,
    seat: &agents::Seat,
) -> Result<Recipe, HubError> {
    let (t, _) = hub.thread(id)?;
    let mut list = profiles((data, config));
    for p in list.iter_mut().filter(|p| p.id == t.profile) {
        seat.agent.clone_into(&mut p.agent);
        (p.account, p.model, p.effort) = (seat.account.clone(), String::new(), String::new());
    }
    let (_, _, recipe) = recipe(
        logins,
        (data, config, &list, &hub.mcp()?),
        (&seat.agent, seat.account.as_deref(), &t.profile),
        PathBuf::new(),
        (Default::default(), t.setup),
    )?;
    Ok(recipe)
}
