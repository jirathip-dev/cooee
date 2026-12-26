use std::collections::HashSet;

use cooee_proto::agents::Agent;
use cooee_proto::api::{AgentRow, ModelList, PersonaPanel};
use cooee_proto::provider::AccountSignIn;
use cooee_proto::{BirdSpecies, PersonaBird};

use super::ModelEntry;

mod birds;

use birds::{BIRDS, first};
pub use birds::{BirdChoice, BirdChoices, bird_choices};

const CHIEF: &str = "chief";

/// What the owner sets of a bot in its sheet; a new one has no `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct BotDraft {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    /// What it does: the line under its name.
    pub about: String,
    pub agent: String,
    /// Its account; none: the agent's best one.
    pub account: Option<String>,
    /// Its model; empty: the agent's own.
    pub model: String,
    /// Its effort; empty: the agent's own.
    pub effort: String,
}

/// An agent on one account, and what a bot can pick there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ModelPlan {
    pub agent: String,
    pub account: Option<String>,
    /// What the owner calls it: `Claude Code · work`.
    pub title: String,
    pub models: Vec<ModelEntry>,
    pub efforts: Vec<String>,
    /// Whether it is signed in.
    pub usable: bool,
}

/// The New bot and Edit bot sheet as it opens.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BotSheet {
    pub draft: BotDraft,
    pub plans: Vec<ModelPlan>,
    /// What goes with it when it is removed; none for Chief and a new bot, which can't be.
    pub removal: Option<String>,
}

fn named(account: Option<&str>) -> Option<&str> {
    account.filter(|a| !matches!(*a, "" | "auto"))
}

impl BotDraft {
    pub(crate) fn of(a: &Agent) -> Self {
        Self {
            id: a.id.clone(),
            name: a.name.clone(),
            avatar: a.avatar.clone(),
            about: a.character.clone(),
            agent: a.agent.clone(),
            account: a.account.clone(),
            model: a.model.clone(),
            effort: a.effort.clone(),
        }
    }

    fn on(&self, agent: &str, account: Option<&str>) -> bool {
        self.agent == agent && named(self.account.as_deref()) == account
    }

    fn seat(&self) -> (&str, Option<&str>, &str, &str) {
        let account = self.account.as_deref();
        (&self.agent, account, &self.model, &self.effort)
    }

    pub(crate) fn write(self, was: &Self, a: &mut Agent) {
        if self.seat() != was.seat() {
            a.agent = self.agent;
            a.account = Some(self.account.unwrap_or_default());
            a.model = self.model;
            a.effort = self.effort;
        }
        if self.name != was.name {
            self.name.trim().clone_into(&mut a.name);
        }
        if self.avatar != was.avatar {
            a.avatar = self.avatar;
        }
        if self.about != was.about {
            self.about.trim().clone_into(&mut a.character);
        }
    }
}

/// `draft` on `plan` with `model` (empty: the agent's own); an effort it can't take is dropped.
#[uniffi::export]
#[must_use]
pub fn pick_model(draft: BotDraft, plan: &ModelPlan, model: String) -> BotDraft {
    if !draft.on(&plan.agent, plan.account.as_deref()) {
        let keeps = plan.efforts.contains(&draft.effort);
        return BotDraft {
            agent: plan.agent.clone(),
            account: plan.account.clone(),
            effort: if keeps { draft.effort } else { String::new() },
            model,
            ..draft
        };
    }
    BotDraft { model, ..draft }
}

/// Whether `draft` runs on `plan` with `model`.
#[uniffi::export]
#[must_use]
pub fn has_model(draft: &BotDraft, plan: &ModelPlan, model: &str) -> bool {
    draft.on(&plan.agent, plan.account.as_deref()) && draft.model == model
}

fn plan_of<'a>(draft: &BotDraft, plans: &'a [ModelPlan]) -> Option<&'a ModelPlan> {
    let mut own = plans.iter();
    own.find(|p| draft.on(&p.agent, p.account.as_deref()))
}

/// The name of `draft`'s model: the agent's for its own model, and nothing before one is picked.
#[uniffi::export]
#[must_use]
pub fn model_label(draft: &BotDraft, plans: &[ModelPlan]) -> String {
    let plan = plan_of(draft, plans);
    if draft.model.is_empty() {
        return plan.map_or_else(|| draft.agent.clone(), |p| p.title.clone());
    }
    let known = plan.and_then(|p| p.models.iter().find(|m| m.id == draft.model));
    known.map_or_else(|| draft.model.clone(), |m| m.name.clone())
}

/// The efforts `draft` can have: the agent's own first, and the one it has.
#[uniffi::export]
#[must_use]
pub fn effort_choices(draft: &BotDraft, plans: &[ModelPlan]) -> Vec<String> {
    let offered = plan_of(draft, plans).map_or_else(Vec::new, |p| p.efforts.clone());
    let mut all = vec![String::new()];
    if !offered.contains(&draft.effort) && !draft.effort.is_empty() {
        all.push(draft.effort.clone());
    }
    all.extend(offered);
    all
}

/// What the owner calls `effort`: `High`.
#[uniffi::export]
#[must_use]
pub fn effort_label(effort: &str) -> String {
    match effort {
        "" => "Default".to_owned(),
        "xhigh" => "Extra high".to_owned(),
        _ => {
            let mut letters = effort.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        }
    }
}

/// Whether `draft` has what the server needs: a name and an agent.
#[uniffi::export]
#[must_use]
pub fn bot_ready(draft: &BotDraft) -> bool {
    !draft.name.trim().is_empty() && !draft.agent.is_empty()
}

fn title(a: &AgentRow, account: Option<&str>) -> String {
    let name = a.name.as_deref().unwrap_or(&a.id);
    match account {
        None => name.to_owned(),
        Some("default") => format!("{name} · main login"),
        Some(account) => format!("{name} · {account}"),
    }
}

fn plans(agents: &[AgentRow], lists: &[ModelList], own: &BotDraft) -> Vec<ModelPlan> {
    let mut all = Vec::new();
    for a in agents {
        let mut mine: Vec<&ModelList> = lists.iter().filter(|l| l.agent == a.id).collect();
        mine.sort_by_key(|l| std::cmp::Reverse(l.seen));
        let mut accounts: Vec<Option<&str>> =
            mine.iter().map(|l| named(Some(&l.account))).collect();
        if own.agent == a.id {
            accounts.push(named(own.account.as_deref()));
        }
        if accounts.is_empty() {
            accounts.push(None);
        }
        accounts.sort_unstable();
        accounts.dedup();
        for account in accounts {
            let theirs = mine.iter().find(|l| named(Some(&l.account)) == account);
            let models = theirs.or_else(|| mine.first()).map(|l| &l.models);
            let models = models.into_iter().flatten().map(|[id, name]| ModelEntry {
                id: id.clone(),
                name: name.clone(),
            });
            all.push(ModelPlan {
                agent: a.id.clone(),
                account: account.map(str::to_owned),
                title: title(a, account),
                models: models.collect(),
                efforts: a.efforts.clone(),
                usable: a.sign_in != Some(AccountSignIn::SignedOut),
            });
        }
    }
    all
}

fn removal(panel: &PersonaPanel) -> Option<String> {
    if panel.persona.id == CHIEF {
        return None;
    }
    let count = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{n} {one}s")),
    };
    let goes = [
        count(panel.routines.len(), "routine"),
        count(panel.notes.len(), "note"),
        count(panel.skills.len(), "skill"),
    ];
    let goes: Vec<String> = goes.into_iter().flatten().collect();
    let goes = if goes.is_empty() {
        "Its rules go with it.".to_owned()
    } else {
        format!("Its {} and rules go with it.", goes.join(", "))
    };
    Some(format!("{goes} Its chats stay. You can’t undo this."))
}

impl BotSheet {
    pub(crate) fn edit(panel: &PersonaPanel, agents: &[AgentRow], lists: &[ModelList]) -> Self {
        let draft = BotDraft::of(&panel.persona);
        Self {
            plans: plans(agents, lists, &draft),
            removal: removal(panel),
            draft,
        }
    }

    pub(crate) fn blank(bots: &[Agent], agents: &[AgentRow], lists: &[ModelList]) -> Self {
        let birds = bots.iter();
        let birds = birds.map(|b| PersonaBird::of(b.avatar.as_deref(), &b.id).species);
        let taken: HashSet<BirdSpecies> = birds.collect();
        let free = BIRDS.into_iter().find(|b| !taken.contains(b));
        let chief = bots.iter().find(|b| b.id == CHIEF);
        let like = chief.map_or_default(BotDraft::of);
        let plans = plans(agents, lists, &like);
        let plan = plan_of(&like, &plans).filter(|p| p.usable);
        let seat = if plan.is_some() {
            like
        } else {
            let first = plans.iter().find(|p| p.usable);
            first.map_or_else(BotDraft::default, |p| {
                pick_model(BotDraft::default(), p, String::new())
            })
        };
        let bird = first(free.unwrap_or(BirdSpecies::Galah));
        Self {
            draft: BotDraft {
                id: String::new(),
                name: String::new(),
                about: String::new(),
                avatar: Some(bird.avatar()),
                ..seat
            },
            plans,
            removal: None,
        }
    }
}

#[cfg(test)]
mod tests;
