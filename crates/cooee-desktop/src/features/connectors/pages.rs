use cooee_ffi::models::{ConnectorSignInInfo, PersonaDetail};

use super::picks::Picks;
use super::signing::SignIn;

#[derive(Default)]
pub(super) struct Client {
    pub(super) connector: String,
    pub(super) id: String,
    pub(super) secret: String,
    pub(super) on_secret: bool,
}

pub(super) enum Page {
    Bot,
    Choose(String),
    Add(String),
    Connector(String),
    Account { connector: String, name: String },
    SignIn(SignIn),
    Client(Client),
    SignOut { connector: String, account: String },
    Remove(String),
}

pub(super) struct Bot {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) picks: Picks,
}

impl Bot {
    pub(super) fn new(bot: &PersonaDetail) -> Self {
        Self {
            id: bot.id.clone(),
            name: bot.name.clone(),
            picks: Picks::new(bot.mcp.clone()),
        }
    }
}

pub(super) struct Pages {
    stack: Vec<Page>,
    pub(super) bot: Option<Bot>,
    pub(super) busy: bool,
    pub(super) problem: Option<(String, String)>,
}

impl Pages {
    pub(super) fn new(bot: Option<Bot>, stack: Vec<Page>) -> Self {
        Self {
            stack,
            bot,
            busy: false,
            problem: None,
        }
    }

    pub(super) fn top(&self) -> Option<&Page> {
        self.stack.last()
    }

    pub(super) fn top_mut(&mut self) -> Option<&mut Page> {
        self.stack.last_mut()
    }

    pub(super) const fn first(&self) -> bool {
        self.stack.len() < 2
    }

    pub(super) fn open(&mut self, page: Page) {
        if !self.busy {
            self.problem = None;
            self.stack.push(page);
        }
    }

    pub(super) fn swap(&mut self, page: Page) {
        self.stack.pop();
        self.stack.push(page);
        self.problem = None;
    }

    pub(super) fn back(&mut self) -> bool {
        if self.first() {
            return false;
        }
        self.stack.pop();
        self.problem = None;
        true
    }

    pub(super) fn forget(&mut self, gone: &str) -> bool {
        self.problem = None;
        self.stack.retain(|page| match page {
            Page::Choose(c) | Page::Connector(c) | Page::Remove(c) => c != gone,
            _ => true,
        });
        !self.stack.is_empty()
    }

    pub(super) fn begin(&mut self) -> bool {
        let free = !self.busy;
        if free {
            self.busy = true;
            self.problem = None;
        }
        free
    }

    pub(super) fn failed(&mut self, at: &str, why: String) {
        self.busy = false;
        self.problem = Some((at.to_owned(), why));
    }

    pub(super) fn why(&self, at: &str) -> Option<String> {
        let mine = self.problem.as_ref().filter(|(place, _)| place == at);
        mine.map(|(_, why)| why.clone())
    }

    pub(super) fn sign_in(&mut self, turn: u64) -> Option<&mut SignIn> {
        match self.stack.last_mut() {
            Some(Page::SignIn(s)) if s.turn() == turn => Some(s),
            _ => None,
        }
    }

    pub(super) fn signing(&mut self) -> Option<&mut SignIn> {
        match self.stack.last_mut() {
            Some(Page::SignIn(s)) => Some(s),
            _ => None,
        }
    }

    pub(super) fn started(
        &mut self,
        turn: u64,
        answer: Result<ConnectorSignInInfo, String>,
    ) -> Option<String> {
        let below = self.stack.iter().rev().nth(1);
        let named = matches!(below, Some(Page::Account { .. }));
        let refused = answer.as_ref().err().filter(|_| named).cloned();
        let open = self.sign_in(turn)?.started(answer);
        if let Some(why) = refused {
            self.back();
            self.failed("", why);
        }
        open
    }

    pub(super) fn signed_in(&mut self) -> bool {
        self.stack.retain(|p| !matches!(p, Page::Account { .. }));
        self.back()
    }

    pub(super) fn text(&mut self) -> Option<&mut String> {
        if self.busy {
            return None;
        }
        match self.stack.last_mut()? {
            Page::Add(address) => Some(address),
            Page::Account { name, .. } => Some(name),
            Page::SignIn(s) => s.typed(),
            Page::Client(c) => Some(if c.on_secret {
                &mut c.secret
            } else {
                &mut c.id
            }),
            _ => None,
        }
    }

    pub(super) fn next(&mut self) {
        if let Some(Page::Client(c)) = self.stack.last_mut() {
            c.on_secret = !c.on_secret;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pages(stack: Vec<Page>) -> Pages {
        Pages::new(None, stack)
    }

    fn signing(turn: u64) -> Page {
        Page::SignIn(SignIn::new("linear".into(), "work".into(), turn))
    }

    #[test]
    fn going_back_ends_at_the_page_it_opened_with_and_stops_a_sign_in() {
        let mut p = pages(vec![Page::Bot]);
        p.open(signing(7));
        assert!(p.sign_in(7).is_some() && p.sign_in(6).is_none());
        assert!(p.back());
        assert!(p.sign_in(7).is_none(), "no one waits for it");
        assert!(matches!(p.top(), Some(Page::Bot)));
        assert!(!p.back(), "the sheet closes");
    }

    fn named(name: &str, turn: u64) -> Pages {
        let account = Page::Account {
            connector: "linear".into(),
            name: name.into(),
        };
        let mut p = pages(vec![Page::Connector("linear".into()), account]);
        p.open(signing(turn));
        p
    }

    fn typed(p: &mut Pages) -> Option<String> {
        p.text().map(|t| t.clone())
    }

    #[test]
    fn a_refused_account_name_stays_typed_with_the_reason_beside_it() {
        let mut p = named("Guy's", 1);
        assert_eq!(p.started(1, Err("not a name".into())), None);
        assert_eq!(typed(&mut p).as_deref(), Some("Guy's"));
        assert_eq!(p.why("").as_deref(), Some("not a name"));
        p.open(signing(2));
        assert_eq!(p.why(""), None);
        assert_eq!(p.started(1, Err("too late".into())), None);
        assert!(p.sign_in(2).is_some(), "an old answer changes nothing");
    }

    #[test]
    fn cancelling_a_new_accounts_sign_in_goes_back_to_its_name_and_finishing_leaves_it() {
        let started = ConnectorSignInInfo {
            flow: "f1".into(),
            help: None,
            open: Some("https://auth.example/".into()),
            until: None,
        };
        let mut p = named("work", 1);
        assert!(p.started(1, Ok(started)).is_some());
        assert!(p.sign_in(1).is_some() && p.back());
        assert_eq!(typed(&mut p).as_deref(), Some("work"));
        p.open(signing(2));
        assert!(p.signed_in());
        assert!(matches!(p.top(), Some(Page::Connector(_))));
    }

    #[test]
    fn a_known_accounts_refused_sign_in_stays_on_its_page() {
        let mut p = pages(vec![Page::Bot, signing(1)]);
        assert_eq!(p.started(1, Err("needs a client".into())), None);
        let why = p.sign_in(1).and_then(|s| s.problem.clone());
        assert_eq!(why.as_deref(), Some("needs a client"));
    }

    #[test]
    fn a_removed_connector_takes_its_pages_with_it() {
        let gone = || vec![Page::Connector("a".into()), Page::Remove("a".into())];
        assert!(!pages(gone()).forget("a"));
        let mut p = pages([vec![Page::Bot], gone()].into_iter().flatten().collect());
        assert!(p.forget("a"));
        assert!(matches!(p.top(), Some(Page::Bot)));
    }

    #[test]
    fn a_refusal_shows_where_it_happened_and_keeps_what_was_typed() {
        let mut p = pages(vec![Page::Add(String::new())]);
        p.text().unwrap().push_str("http://mcp.example.com");
        assert!(p.begin() && !p.begin());
        assert!(p.text().is_none(), "nothing changes while it is sent");
        p.failed("", "isn't an https URL".into());
        assert_eq!(p.why("").as_deref(), Some("isn't an https URL"));
        assert_eq!(p.why("linear"), None);
        assert_eq!(
            p.text().map(|t| t.clone()).as_deref(),
            Some("http://mcp.example.com")
        );
    }

    #[test]
    fn tab_moves_between_a_clients_two_fields() {
        let mut p = pages(vec![Page::Client(Client::default())]);
        p.text().unwrap().push_str("app");
        p.next();
        p.text().unwrap().push_str("s3cret");
        let Some(Page::Client(c)) = p.top() else {
            panic!("the client page");
        };
        assert_eq!((c.id.as_str(), c.secret.as_str()), ("app", "s3cret"));
    }
}
