mod add;
mod bot;
mod calls;
mod detail;
mod page;
mod pages;
mod picks;
mod sheet;
mod sign_in;
mod signing;

pub(crate) use page::PAGE;

use std::collections::HashMap;

use cooee_ffi::models::{
    BotConnector, ConnectorInfo, ConnectorPick, ConnectorsData, PickChange, bot_connectors,
};

use self::pages::Bot;

#[derive(Default)]
pub(crate) struct Connectors {
    data: Option<ConnectorsData>,
    had: HashMap<String, Vec<ConnectorPick>>,
    turns: u64,
}

impl Connectors {
    pub(crate) fn keep(&mut self, data: Option<ConnectorsData>) {
        if data.is_some() {
            self.data = data;
        }
    }

    const fn known(&self) -> bool {
        self.data.is_some()
    }

    fn of_bot(&self, picks: &[ConnectorPick]) -> Vec<BotConnector> {
        let mut rows = bot_connectors(self.all().to_vec(), picks.to_vec());
        if !self.known() {
            for row in &mut rows {
                row.about.clear();
            }
        }
        rows
    }

    fn change(
        &mut self,
        bot: &mut Bot,
        change: PickChange,
    ) -> Option<(String, Vec<ConnectorPick>)> {
        let had = self.remember(&bot.id, &bot.picks.now);
        let send = bot.picks.change(self.all(), had, change)?;
        Some((bot.id.clone(), send))
    }

    fn remember(&mut self, bot: &str, now: &[ConnectorPick]) -> Vec<ConnectorPick> {
        let had = self.had.entry(bot.to_owned()).or_default();
        had.retain(|old| now.iter().all(|p| p.server != old.server));
        had.extend_from_slice(now);
        had.clone()
    }

    fn forget(&mut self, connector: &str) {
        for had in self.had.values_mut() {
            had.retain(|p| p.server != connector);
        }
    }

    fn all(&self) -> &[ConnectorInfo] {
        self.data.as_ref().map_or(&[], |d| &d.connectors)
    }

    fn catalogue(&self) -> &[ConnectorInfo] {
        self.data.as_ref().map_or(&[], |d| &d.catalogue)
    }

    fn info(&self, name: &str) -> Option<&ConnectorInfo> {
        self.all().iter().find(|c| c.name == name)
    }

    fn label(&self, name: &str) -> String {
        let found = self.info(name);
        found.map_or_else(|| name.to_owned(), |c| c.label.clone())
    }

    const fn turn(&mut self) -> u64 {
        self.turns += 1;
        self.turns
    }
}

#[cfg(test)]
mod tests;
