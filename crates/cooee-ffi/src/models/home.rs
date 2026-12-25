use cooee_proto::agents::{Agent, Role};
use cooee_proto::api::Home;
use cooee_proto::{BirdMood, PersonaBird, Summary, mention_handle, mention_key, mentions};

use crate::client::search::SearchPart;

/// How a row's last line is toned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Tone {
    Plain,
    Working,
    Needs,
    Done,
    Fail,
    Warn,
    Mute,
}

impl Tone {
    /// The tone a thread's `state` gives its row.
    #[must_use]
    pub fn of(state: &str) -> Self {
        match state {
            "working" | "connecting" => Self::Working,
            "blocked" => Self::Needs,
            "done" => Self::Done,
            "error" | "unconnected" => Self::Fail,
            "limited" => Self::Warn,
            "ended" => Self::Mute,
            _ => Self::Plain,
        }
    }
}

/// The mood a thread's `state` puts its bird in.
#[must_use]
pub fn mood(state: &str) -> BirdMood {
    match state {
        "working" => BirdMood::Working,
        "connecting" => BirdMood::Thinking,
        "blocked" | "limited" => BirdMood::NeedsYou,
        "ended" => BirdMood::Sleeping,
        _ => BirdMood::Idle,
    }
}

/// A persona as the app shows it: its bird, name, Chief or not, and what it runs on.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonaCard {
    pub id: String,
    pub name: String,
    pub chief: bool,
    pub pinned: bool,
    pub bird: PersonaBird,
    /// shed's agent record (`claude`, `codex`).
    pub agent: String,
    /// The model (empty: the agent's default).
    pub model: String,
    /// What it's for, in a line.
    pub job: String,
}

fn job(p: &Agent) -> String {
    p.character
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .to_owned()
}

impl PersonaCard {
    fn new(p: &Agent) -> Self {
        Self {
            id: p.id.clone(),
            name: p.name.clone(),
            chief: p.role == Role::Chief,
            pinned: p.pinned,
            bird: PersonaBird::of(p.avatar.as_deref(), &p.id),
            agent: p.agent.clone(),
            model: p.model.clone(),
            job: job(p),
        }
    }
}

/// A bird on the pinned strip.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PinnedBird {
    pub persona: PersonaCard,
    /// Its newest chat's mood.
    pub mood: BirdMood,
    /// Unseen items across its open chats: a dot while above 0.
    pub unread: u32,
}

/// A bot in a group.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Seated {
    pub id: String,
    pub name: String,
    pub bird: PersonaBird,
    /// What it's for, in a line.
    pub job: String,
    /// What to write after `@` to name it.
    pub handle: String,
}

impl Seated {
    /// Bot `id` as `home` knows it.
    #[must_use]
    pub fn of(home: &Home, id: &str) -> Self {
        let bot = home.personas.iter().find(|p| p.persona.id == id);
        Self::new(id, bot.map(|p| &p.persona))
    }

    fn new(id: &str, bot: Option<&Agent>) -> Self {
        let name = bot.map_or(id, |p| p.name.as_str());
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            bird: PersonaBird::of(bot.and_then(|p| p.avatar.as_deref()), id),
            job: bot.map_or_else(String::new, job),
            handle: mention_handle(id, name),
        }
    }
}

/// `text` in runs, those naming one of `bots` or the owner marked.
#[uniffi::export]
#[must_use]
pub fn mention_parts(text: &str, bots: &[Seated]) -> Vec<SearchPart> {
    let ours = |key: &str| {
        matches!(key, "you" | "owner")
            || bots
                .iter()
                .any(|b| key == mention_key(&b.id) || key == mention_key(&b.name))
    };
    let mut parts = Vec::new();
    let mut push = |text: Option<&str>, marked| {
        let text = text.unwrap_or_default().to_owned();
        if !text.is_empty() {
            parts.push(SearchPart { text, marked });
        }
    };
    let mut from = 0;
    for (at, _) in mentions(text).filter(|(_, key)| ours(key)) {
        push(text.get(from..at.start), false);
        push(text.get(at.clone()), true);
        from = at.end;
    }
    push(text.get(from..), false);
    parts
}

/// One chat's row.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SessionRow {
    pub id: String,
    /// The persona's name, else the thread's title.
    pub title: String,
    pub last: String,
    pub tone: Tone,
    pub mood: BirdMood,
    pub bird: PersonaBird,
    /// The persona's id (empty: a plain thread).
    pub persona: String,
    /// When the last item was made, Unix milliseconds.
    pub at: Option<u64>,
    pub unseen: u32,
    /// A group's bots, in the order they answer.
    pub members: Vec<Seated>,
    pub about: ChatAbout,
}

/// What a chat's menu reads: how the chat stands now.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChatAbout {
    pub unread: bool,
    pub muted: bool,
    /// Whether its bot is pinned; none for Chief, who always is, and for a chat with no bot.
    pub pinned: Option<bool>,
    /// Its bot.
    pub bot: Option<String>,
}

impl ChatAbout {
    /// How chat `thread` of `home` stands at `now` (Unix milliseconds); none when it's gone.
    #[must_use]
    pub fn of(home: &Home, thread: &str, now: u64) -> Option<Self> {
        let chat = home.threads.iter().find(|t| t.id == thread)?;
        let bot = home.personas.iter().find(|p| p.persona.id == chat.persona);
        Some(Self::new(chat, bot.map(|b| &b.persona), now))
    }

    fn new(t: &Summary, bot: Option<&Agent>, now: u64) -> Self {
        Self {
            unread: t.unread,
            muted: t.muted > now,
            pinned: bot.filter(|b| b.role != Role::Chief).map(|b| b.pinned),
            bot: bot.map(|b| b.id.clone()),
        }
    }
}

/// The Sessions screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct Sessions {
    /// The pinned personas (every persona when none is pinned).
    pub pinned: Vec<PinnedBird>,
    /// The open chats, newest first as the server lists them.
    pub rows: Vec<SessionRow>,
    /// Every persona, for the new-chat picker.
    pub personas: Vec<PersonaCard>,
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Sessions {
    /// The screen `home` holds at `now` (Unix milliseconds); archived chats stay off it.
    #[must_use]
    pub fn new(home: &Home, now: u64) -> Self {
        let agents: Vec<&Agent> = home.personas.iter().map(|p| &p.persona).collect();
        let open: Vec<&Summary> = home.threads.iter().filter(|t| !t.archived).collect();
        let personas: Vec<PersonaCard> = agents.iter().map(|p| PersonaCard::new(p)).collect();
        let any_pinned = personas.iter().any(|p| p.pinned);
        let mut pinned: Vec<PinnedBird> = personas
            .iter()
            .filter(|p| p.chief || p.pinned || !any_pinned)
            .map(|p| {
                let mine = open.iter().filter(|t| t.persona == p.id);
                PinnedBird {
                    persona: p.clone(),
                    mood: mine
                        .clone()
                        .next()
                        .map_or(BirdMood::Idle, |t| mood(&t.state)),
                    unread: count(mine.map(|t| t.unseen).sum()),
                }
            })
            .collect();
        pinned.sort_by_key(|p| !p.persona.chief);
        let rows = open.iter().map(|t| row(t, &agents, now)).collect();
        Self {
            pinned,
            rows,
            personas,
        }
    }
}

fn row(t: &Summary, agents: &[&Agent], now: u64) -> SessionRow {
    let bot = agents.iter().find(|p| p.id == t.persona);
    let seated = |id: &String| Seated::new(id, agents.iter().copied().find(|p| &p.id == id));
    let key = bot.map_or(t.agent.as_str(), |p| p.id.as_str());
    SessionRow {
        id: t.id.clone(),
        title: bot.map_or_else(|| t.title.clone(), |p| p.name.clone()),
        last: t.last.clone(),
        tone: Tone::of(&t.state),
        mood: mood(&t.state),
        bird: PersonaBird::of(bot.and_then(|p| p.avatar.as_deref()), key),
        persona: t.persona.clone(),
        at: t.at,
        unseen: count(t.unseen),
        members: t.members.iter().map(seated).collect(),
        about: ChatAbout::new(t, bot.copied(), now),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cooee_proto::api::codec;

    const HOME: &str = r#"{"threads":[
        {"id":"t1","title":"Kestrel","persona":"analyst","state":"working","last":"Adding up","at":5,"unseen":2},
        {"id":"t2","title":"Old","persona":"chief","state":"done","last":"x","archived":true,"unseen":9},
        {"id":"t3","title":"Plain chat","agent":"codex","state":"blocked","last":"Allow?"},
        {"id":"t4","title":"Friday trip","state":"working","last":"You: hi","members":["analyst","gone"]}],
      "personas":[
        {"id":"chief","name":"Chief","role":"chief","character":"","instructions":"","folder":"","agent":"claude","model":"","effort":"","unread":0},
        {"id":"analyst","name":"Analyst","avatar":"bird-wren-1","character":"\nReads filings\nand more","instructions":"","folder":"","agent":"codex","model":"gpt-5.5","effort":"","unread":2}]}"#;

    #[test]
    fn chief_stays_first_even_when_only_another_persona_is_explicitly_pinned() {
        let mut home: Home = codec::decode(HOME.as_bytes()).unwrap();
        home.personas.reverse();
        home.personas[0].persona.pinned = true;
        let s = Sessions::new(&home, 0);
        assert_eq!(s.pinned.len(), 2);
        assert!(s.pinned[0].persona.chief);
        assert_eq!(s.pinned[1].persona.name, "Analyst");
    }

    #[test]
    fn sessions_tone_rows_pin_every_persona_and_drop_the_archived() {
        let home: Home = codec::decode(HOME.as_bytes()).unwrap();
        let s = Sessions::new(&home, 0);
        let ids: Vec<&str> = s.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["t1", "t3", "t4"]);
        let seats: Vec<_> = s.rows[2]
            .members
            .iter()
            .map(|m| (m.id.as_str(), m.name.as_str(), m.bird.colorway))
            .collect();
        assert_eq!(seats[0], ("analyst", "Analyst", 1));
        assert_eq!((seats[1].0, seats[1].1), ("gone", "gone"));
        let bots = &s.rows[2].members;
        assert_eq!(
            (bots[0].job.as_str(), bots[0].handle.as_str()),
            ("Reads filings", "Analyst")
        );
        assert_eq!(s.personas[1].job, "Reads filings");
        let parts = mention_parts("Ask @analyst, @you or @nobody", bots);
        let marked: Vec<&str> = parts
            .iter()
            .filter(|p| p.marked)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(marked, ["@analyst", "@you"]);
        assert_eq!(
            parts.iter().map(|p| p.text.as_str()).collect::<String>(),
            "Ask @analyst, @you or @nobody"
        );
        assert_eq!(
            (s.rows[0].title.as_str(), s.rows[0].tone),
            ("Analyst", Tone::Working)
        );
        assert_eq!(
            (s.rows[1].title.as_str(), s.rows[1].tone),
            ("Plain chat", Tone::Needs)
        );
        assert_eq!(s.rows[1].mood, BirdMood::NeedsYou);
        assert_eq!(s.pinned.len(), 2);
        assert!(s.pinned[0].persona.chief);
        assert_eq!((s.pinned[0].unread, s.pinned[1].unread), (0, 2));
        assert_eq!(s.pinned[1].persona.bird.colorway, 1);
    }
}
