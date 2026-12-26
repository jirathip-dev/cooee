use super::words::{asks, titled};
use super::{ConnectorInfo, ConnectorPick};

const SIGNED_IN: &str = "signed_in";
const FIRST: &str = "default";

/// One account a bot may call a connector as.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BotAccount {
    pub name: String,
    pub label: String,
    pub signed_in: bool,
    /// Whether the bot uses it.
    pub on: bool,
}

/// One tool a bot may use.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BotTool {
    pub name: String,
    pub label: String,
    /// `Asks first`, or empty for one that only reads.
    pub about: String,
    pub on: bool,
}

/// One connector in a bot's list, in the words both apps show.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BotConnector {
    pub name: String,
    pub label: String,
    pub about: String,
    /// Whether the bot may use it.
    pub on: bool,
    /// The account its `Sign in` button signs in; none: it needs no sign-in now.
    pub sign_in: Option<String>,
    pub accounts: Vec<BotAccount>,
    /// Its tools, when they can be chosen one by one.
    pub tools: Vec<BotTool>,
}

/// One change to what a bot may use.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum PickChange {
    Use {
        connector: String,
        on: bool,
    },
    Account {
        connector: String,
        account: String,
    },
    Tool {
        connector: String,
        tool: String,
        on: bool,
    },
}

pub(super) fn signed_in(c: &ConnectorInfo, account: &str) -> bool {
    c.accounts
        .iter()
        .any(|a| a.name == account && a.state == SIGNED_IN)
}

fn first_account(c: &ConnectorInfo) -> Option<String> {
    let ready = c.accounts.iter().find(|a| a.state == SIGNED_IN);
    ready.or(c.accounts.first()).map(|a| a.name.clone())
}

fn known(c: &ConnectorInfo, limit: Option<&Vec<String>>) -> Vec<String> {
    let reviewed = c.tools.read.iter().chain(&c.tools.write);
    let mut all: Vec<String> = reviewed.filter(|_| c.reviewed).cloned().collect();
    for tool in limit.into_iter().flatten() {
        if !all.contains(tool) {
            all.push(tool.clone());
        }
    }
    all
}

fn accounts(c: &ConnectorInfo, used: Option<&str>) -> Vec<BotAccount> {
    let mut names: Vec<&str> = c.accounts.iter().map(|a| a.name.as_str()).collect();
    if let Some(gone) = used.filter(|u| !names.contains(u)) {
        names.push(gone);
    }
    let one = |name: &str| BotAccount {
        name: name.to_owned(),
        label: titled(name),
        signed_in: signed_in(c, name),
        on: used == Some(name),
    };
    names.into_iter().map(one).collect()
}

fn row(c: &ConnectorInfo, pick: Option<&ConnectorPick>) -> BotConnector {
    let needs = c.auth != "none";
    let account = match pick {
        Some(pick) => pick.account.clone(),
        None => first_account(c),
    };
    let used = pick.and(account.as_deref());
    let unnamed = needs && pick.is_some() && account.is_none();
    let wanted = account.clone().unwrap_or_else(|| FIRST.to_owned());
    let ready = !needs || signed_in(c, &wanted) || (unnamed && first_account(c).is_some());
    let limit = pick.and_then(|p| p.tools.as_ref());
    let may = |tool: &str| limit.is_none_or(|l| l.iter().any(|t| t == tool));
    let tools: Vec<BotTool> = known(c, limit)
        .into_iter()
        .map(|name| BotTool {
            label: titled(&name),
            about: if c.tools.read.contains(&name) {
                String::new()
            } else {
                "Asks first".to_owned()
            },
            on: pick.is_some() && may(&name),
            name,
        })
        .collect();
    let when = if tools.is_empty() {
        "before each use"
    } else if tools.iter().any(|t| may(&t.name) && !t.about.is_empty()) {
        "before changes"
    } else {
        ""
    };
    let about = if !ready {
        "Signed out".to_owned()
    } else if !c.enabled {
        "Turned off".to_owned()
    } else if unnamed {
        "Choose an account".to_owned()
    } else {
        asks(account.as_deref().filter(|_| needs), when)
    };
    BotConnector {
        name: c.name.clone(),
        label: c.label.clone(),
        about,
        on: pick.is_some(),
        sign_in: (!ready).then_some(wanted),
        accounts: if needs { accounts(c, used) } else { Vec::new() },
        tools,
    }
}

#[uniffi::export]
#[must_use]
#[allow(
    clippy::needless_pass_by_value,
    reason = "UniFFI hands an exported function owned values"
)]
/// What a bot with `picks` may use of `connectors`, one row each; a pick whose connector is gone keeps its row, so it can be turned off.
pub fn bot_connectors(
    connectors: Vec<ConnectorInfo>,
    picks: Vec<ConnectorPick>,
) -> Vec<BotConnector> {
    let pick = |name: &str| picks.iter().find(|p| p.server == name);
    let rows = connectors.iter().map(|c| row(c, pick(&c.name)));
    let gone = picks
        .iter()
        .filter(|p| !connectors.iter().any(|c| c.name == p.server));
    let gone = gone.map(|p| BotConnector {
        name: p.server.clone(),
        label: titled(&p.server),
        about: "Removed".to_owned(),
        on: true,
        sign_in: None,
        accounts: Vec::new(),
        tools: Vec::new(),
    });
    rows.chain(gone).collect()
}

fn turned_on(
    c: Option<&ConnectorInfo>,
    before: Option<ConnectorPick>,
    server: String,
) -> ConnectorPick {
    let first = c.map(|c| first_account(c).unwrap_or_else(|| FIRST.to_owned()));
    let Some(mut pick) = before else {
        return ConnectorPick {
            server,
            account: first,
            tools: None,
        };
    };
    let ready = |account: &String| c.is_some_and(|c| signed_in(c, account));
    if !pick.account.as_ref().is_some_and(ready) && first.as_ref().is_some_and(ready) {
        pick.account = first;
    }
    pick
}

#[uniffi::export]
#[must_use]
#[allow(
    clippy::needless_pass_by_value,
    reason = "UniFFI hands an exported function owned values"
)]
/// A bot's `picks` after `change`; one turned on again gets back what it `had`. Turning off the last tool turns the connector off.
pub fn picked(
    connectors: Vec<ConnectorInfo>,
    mut picks: Vec<ConnectorPick>,
    had: Vec<ConnectorPick>,
    change: PickChange,
) -> Vec<ConnectorPick> {
    let info = |name: &str| connectors.iter().find(|c| c.name == name);
    let at = |picks: &[ConnectorPick], name: &str| picks.iter().position(|p| p.server == name);
    match change {
        PickChange::Use { connector, on } => match (on, at(&picks, &connector)) {
            (true, None) => {
                let c = info(&connector).filter(|c| c.auth != "none");
                let before = had.into_iter().find(|p| p.server == connector);
                picks.push(turned_on(c, before, connector));
            }
            (false, Some(_)) => picks.retain(|p| p.server != connector),
            _ => {}
        },
        PickChange::Account { connector, account } => {
            if let Some(pick) = picks.iter_mut().find(|p| p.server == connector) {
                pick.account = Some(account);
            }
        }
        PickChange::Tool {
            connector,
            tool,
            on,
        } => {
            let (Some(i), Some(c)) = (at(&picks, &connector), info(&connector)) else {
                return picks;
            };
            if let Some(pick) = picks.get_mut(i) {
                let all = known(c, pick.tools.as_ref());
                let had = pick.tools.take().unwrap_or_else(|| all.clone());
                let keeps = |t: &String| if *t == tool { on } else { had.contains(t) };
                let mut left: Vec<String> = all.into_iter().filter(keeps).collect();
                if on && !left.contains(&tool) {
                    left.push(tool);
                }
                pick.tools = Some(left);
            }
            picks.retain(|p| p.server != connector || p.tools.as_ref() != Some(&Vec::new()));
        }
    }
    picks
}

#[cfg(test)]
mod tests;
