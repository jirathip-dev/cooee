use std::path::Path;

use super::{Asked, Brief, Effect, Place, Request, Rule, Verdict, hidden, spaced};
use crate::{
    Body, Card,
    action::{Action, Kind},
    shed_proto::ApprovalOption,
};

const YES: &str = "allow_once";

const NO: &str = "reject_once";

fn offered<'a>(
    options: &'a [ApprovalOption],
    kind: &str,
    prefix: &str,
) -> Option<&'a ApprovalOption> {
    let o = options.iter().find(|o| o.kind == kind);
    let o = o.or_else(|| options.iter().find(|o| o.kind.starts_with(prefix)));
    let unsaid =
        |o: &&ApprovalOption| !o.kind.starts_with("allow") && !o.kind.starts_with("reject");
    let mut unsaid = options.iter().filter(unsaid);
    o.or_else(|| unsaid.find(|o| o.id.starts_with(prefix)))
}

#[must_use]
pub fn harness_option(options: &[ApprovalOption], kind: &str, prefix: &str) -> String {
    offered(options, kind, prefix).map_or_else(String::new, |o| o.id.clone())
}

fn button(id: &str, word: &str, theirs: &ApprovalOption) -> ApprovalOption {
    let name = spaced(&theirs.name);
    let lasts = theirs.kind.ends_with("_always");
    let word = if lasts {
        format!("{word} and don’t ask again")
    } else {
        word.to_owned()
    };
    let plain = matches!(theirs.kind.as_str(), YES | NO) || name.is_empty();
    ApprovalOption {
        id: id.to_owned(),
        name: if plain {
            word
        } else {
            format!("{word} (“{name}”)")
        },
        kind: theirs.kind.clone(),
    }
}

impl Asked {
    /// Shed's request `id` with the harness's `options`, and the rule Always allow would save for `a` in `folder`.
    #[must_use]
    pub fn of(id: String, options: &[ApprovalOption], a: &Action, folder: &Path) -> Self {
        let yes = offered(options, YES, "allow");
        let no = offered(options, NO, "reject");
        let named = |o: Option<&ApprovalOption>| o.map_or_else(String::new, |o| o.id.clone());
        Self {
            id,
            allow: named(yes),
            deny: named(no),
            rule: Rule::proposed(a, folder),
            offered: yes.into_iter().chain(no).cloned().collect(),
            brief: Brief::default(),
        }
    }

    fn theirs(&self, id: &str) -> Option<&ApprovalOption> {
        self.offered.iter().find(|o| o.id == id)
    }

    fn is(&self, id: &str, kind: &str) -> bool {
        self.theirs(id).is_some_and(|o| o.kind == kind)
    }

    /// The harness option a rule's verdict answers with: only a one-time yes, or an option that is surely a no (`None`: it asks the owner).
    #[must_use]
    pub fn ruled(&self, verdict: &Verdict) -> Option<&str> {
        let (option, sure) = match verdict.effect {
            Effect::Ask => return None,
            Effect::Allow => (&self.allow, self.is(&self.allow, YES)),
            Effect::Deny => {
                let no = self.theirs(&self.deny);
                (&self.deny, no.is_some_and(|o| o.kind.starts_with("reject")))
            }
        };
        Some(option.as_str()).filter(|o| sure && !o.is_empty())
    }

    /// The harness option the owner's tap (`allow`, `always` or `deny`) sends.
    pub fn harness(&self, option: &str) -> Result<&str, String> {
        let theirs = match option {
            "allow" | "always" => &self.allow,
            "deny" => &self.deny,
            o => return Err(format!("no option {o}: allow, always or deny")),
        };
        if theirs.is_empty() {
            return Err(format!("the agent gave no way to {option} this"));
        }
        Ok(theirs)
    }

    /// Whether a notification may answer it: its line says it all, the yes and the no are both one-time, and it names shed's request.
    #[must_use]
    pub fn answerable(&self) -> bool {
        let real = !(self.id.is_empty() || self.allow.is_empty() || self.deny.is_empty());
        real && self.brief.whole && self.is(&self.allow, YES) && self.is(&self.deny, NO)
    }

    /// The rule Always allow saves at `now`, made by the card.
    #[must_use]
    pub fn always(&self, now: u64) -> Rule {
        Rule {
            by: "card".to_owned(),
            at: now,
            ..self.rule.clone()
        }
    }

    fn buttons(&self, a: &Action) -> Vec<ApprovalOption> {
        let sticks = !(a.kind == Kind::Run && hidden(&a.subject));
        let always = (sticks && self.is(&self.allow, YES)).then(|| ApprovalOption {
            id: "always".to_owned(),
            name: format!("Always allow {}", self.rule.what()),
            kind: "allow_always".to_owned(),
        });
        let made = |id, word, theirs: &str| self.theirs(theirs).map(|o| button(id, word, o));
        let allow = made("allow", "Allow", &self.allow);
        let deny = made("deny", "Deny", &self.deny);
        [allow, always, deny].into_iter().flatten().collect()
    }
}

/// The persona's card for `a` in `place`, keeping `asked` so a restart can answer: Allow and Deny where the harness has them, each saying so when the harness's own lasts, and Always allow <what> beside a one-time Allow; a command hiding another (`$(..)`, backticks) gets no Always allow, as no saved rule would ever answer it.
#[must_use]
pub fn approval(a: Action, mut asked: Asked, place: &Place, request: &Request) -> Body {
    let paths = request.paths(a.kind);
    asked.brief = Brief::of(&a, request, &paths, place);
    let options = asked.buttons(&a);
    let runs_in = Some(a.place(&place.folder)).filter(|at| *at != place.folder);
    let mut card = Card {
        action: Some(a.kind),
        folder: Some(place.folder.display().to_string()),
        why: a.why,
        request: Some(Box::new(asked)),
        ..Card::default()
    };
    card.reach.paths = paths;
    card.reach.runs_in = runs_in.map(|at| at.display().to_string());
    card.reach.op = request.op();
    card.reach.call.clone_from(&request.tool_call);
    Body::Approval {
        tool: a.subject,
        options,
        tapped: None,
        chosen: None,
        card,
    }
}
