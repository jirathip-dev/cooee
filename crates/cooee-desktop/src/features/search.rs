mod keys;
mod reader;
mod views;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::app::Desk;
use crate::features::chat::draft::{AttachedFile, Composer};
use crate::features::chat::view::found::Found;
use crate::features::home::state::Row;
use cooee_ffi::client::search::{HistoryLine, MessageHit, chat_name_matches};
use gpui::{Context, ScrollHandle};

#[derive(Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Fetching,
    Found,
    Failed,
    Shorter,
}

#[derive(Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Hidden,
    Editing,
    Selected,
}

#[derive(Default, PartialEq, Eq, Hash)]
pub(crate) enum Draft {
    #[default]
    Unassigned,
    New(String),
    Thread(String),
}

#[derive(Default)]
pub(crate) struct Search {
    mode: Mode,
    query: String,
    scope: Option<String>,
    revision: u64,
    phase: Phase,
    changed: Option<Instant>,
    hits: Vec<MessageHit>,
    pub(crate) visit: Option<Visit>,
    index: usize,
    drafts: HashMap<Draft, Composer>,
    draft_owner: Draft,
    list: ScrollHandle,
}

pub(crate) struct Visit {
    hit: MessageHit,
    lines: Vec<HistoryLine>,
    failed: bool,
    found: Found,
}

impl Search {
    fn reveal(&mut self, scope: Option<String>) {
        if self.scope != scope || self.visit.is_some() {
            self.close();
        }
        self.scope = scope;
        self.mode = if self.query.is_empty() {
            Mode::Editing
        } else {
            Mode::Selected
        };
    }

    pub(crate) fn close(&mut self) {
        self.mode = Mode::Hidden;
        self.scope = None;
        self.visit = None;
        self.edit(String::new());
    }

    fn edit(&mut self, text: String) {
        self.revision = self.revision.wrapping_add(1);
        self.query = text;
        self.changed = Some(Instant::now());
        self.hits.clear();
        self.index = 0;
        self.list.scroll_to_item(0);
        self.phase = if self.query.trim().is_empty() {
            Phase::Idle
        } else if self.query.trim().len() > 1024 || self.query.split_whitespace().count() > 128 {
            Phase::Shorter
        } else {
            Phase::Waiting
        };
    }

    fn complete(&mut self, revision: u64, result: Option<Vec<MessageHit>>) {
        if revision != self.revision || self.mode == Mode::Hidden || self.visit.is_some() {
            return;
        }
        self.phase = if result.is_some() {
            Phase::Found
        } else {
            Phase::Failed
        };
        self.hits = result.unwrap_or_default();
    }

    fn name_matches(&self, row: &Row) -> bool {
        self.scope.is_none() && chat_name_matches(&row.name, &self.query)
    }

    fn request(&mut self, hit: MessageHit) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        let marked = hit.parts.iter().filter(|p| p.marked);
        self.visit = Some(Visit {
            found: Found::new(hit.item, marked.map(|p| p.text.clone()).collect()),
            hit,
            lines: vec![],
            failed: false,
        });
        self.revision
    }

    fn received(&mut self, ticket: u64, lines: Vec<HistoryLine>) {
        if ticket != self.revision {
            return;
        }
        let Some(visit) = &mut self.visit else { return };
        visit.failed = lines.iter().all(|line| line.id != visit.hit.item);
        if !visit.failed {
            visit.lines = lines;
        }
    }

    fn switch(&mut self, editor: &mut Composer, target: Draft) {
        if self.draft_owner == target {
            return;
        }
        let from = std::mem::replace(&mut self.draft_owner, target);
        let previous = std::mem::replace(
            editor,
            self.drafts.remove(&self.draft_owner).unwrap_or_default(),
        );
        if !previous.text().is_empty() || !previous.files().is_empty() {
            self.drafts.insert(from, previous);
        }
    }

    fn give_back(
        &mut self,
        editor: &mut Composer,
        to: Draft,
        text: &str,
        files: Vec<AttachedFile>,
    ) {
        if self.draft_owner == to {
            editor.give_back(text, files);
        } else {
            self.drafts.entry(to).or_default().give_back(text, files);
        }
    }
}

impl Desk {
    pub(crate) fn found(&self) -> Option<&Found> {
        self.search.visit.as_ref().map(|v| &v.found)
    }

    pub(crate) fn visited(&self) -> Option<&Row> {
        let visit = self.search.visit.as_ref()?;
        self.home.row(&visit.hit.thread)
    }

    pub(crate) fn names(&self) -> Vec<&Row> {
        self.home
            .sidebar
            .rows
            .iter()
            .filter(|r| self.search.name_matches(r))
            .collect()
    }

    pub(crate) fn reset_search(&mut self) {
        let revision = self.search.revision.wrapping_add(1);
        self.search = Search {
            revision,
            ..Search::default()
        };
        self.chat.composer.draft = Composer::default();
    }

    pub(crate) fn leave_search(&mut self) {
        self.search.close();
    }

    pub(crate) fn give_back(&mut self, to: Draft, text: &str, files: Vec<AttachedFile>) {
        let editor = &mut self.chat.composer.draft;
        self.search.give_back(editor, to, text, files);
    }

    pub(crate) fn compose_new(&mut self, persona: Option<&str>) {
        self.leave_search();
        let target = persona.map_or(Draft::Unassigned, |id| Draft::New(id.to_owned()));
        self.search.switch(&mut self.chat.composer.draft, target);
    }

    pub(crate) fn compose_in(&mut self, thread: &str) {
        self.search.switch(
            &mut self.chat.composer.draft,
            Draft::Thread(thread.to_owned()),
        );
    }

    pub(crate) fn check_scope(&mut self) {
        let visible = |id: &str| self.home.sidebar.rows.iter().any(|r| r.thread == id);
        if self.search.scope.as_deref().is_some_and(|id| !visible(id))
            || self
                .search
                .visit
                .as_ref()
                .is_some_and(|v| !visible(&v.hit.thread))
        {
            self.search.close();
        }
        self.search.hits.retain(|h| visible(&h.thread));
    }

    pub(crate) fn dismiss_search(&mut self, cx: &mut Context<Self>) {
        self.search.close();
        self.read_open(cx);
    }

    fn reveal_search(&mut self, scope: Option<String>, cx: &mut Context<Self>) {
        self.settings.open = false;
        self.chat.close_menus();
        self.search.reveal(scope);
        cx.notify();
    }

    pub(crate) fn poll_search(&mut self, cx: &mut Context<Self>) -> bool {
        if self.search.visit.is_some()
            || self.search.phase != Phase::Waiting
            || self
                .search
                .changed
                .is_none_or(|t| t.elapsed() < Duration::from_millis(180))
        {
            return false;
        }
        self.search.phase = Phase::Fetching;
        let ticket = self.search.revision;
        let (q, scope) = (self.search.query.clone(), self.search.scope.clone());
        self.call_handled(
            cx,
            async move |c| c.search_messages(q, scope).await,
            move |desk, hits, _| {
                desk.search.complete(ticket, Some(hits));
                desk.check_scope();
            },
            move |desk, _, _| desk.search.complete(ticket, None),
        );
        true
    }

    fn goto_hit(&mut self, hit: MessageHit, cx: &mut Context<Self>) {
        if !self
            .home
            .sidebar
            .rows
            .iter()
            .any(|r| r.thread == hit.thread)
        {
            return;
        }
        let ticket = self.search.request(hit.clone());
        self.call_handled(
            cx,
            async move |c| c.message_context(hit.thread, hit.item).await,
            move |desk, lines, _| desk.search.received(ticket, lines),
            move |desk, _, _| desk.search.received(ticket, vec![]),
        );
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
