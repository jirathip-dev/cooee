//! A chat card as Swift draws it ([`CardView`]), made from core's [`ChatCard`]: a persona's own card (prose, a
//! choice, a table, a chart, a form) or one waiting on the owner ([`AskCard`]: an approval, a run card, a secret, a
//! config change, a proposal, a thread pick), flattened so a view reads one record whatever its kind.

use cooee_proto::{Asked, ChartKind, ChatCard, Input};

/// A card in the chat.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum CardView {
    /// Markdown.
    Prose { markdown: String },
    /// 2 to 4 options, the recommended one first; `answered` is the line under it once the owner picked.
    Choice {
        question: String,
        options: Vec<CardOption>,
        recommended: Option<String>,
        other: Option<String>,
        answered: Option<String>,
    },
    /// A comparison.
    Table {
        title: String,
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    /// A bar, line or pie chart.
    Chart {
        title: String,
        kind: ChartKind,
        x: Vec<String>,
        series: Vec<ChartSeries>,
    },
    /// Fields and a submit button.
    Form {
        title: String,
        fields: Vec<FormField>,
        submit: String,
        answered: Option<String>,
    },
    /// A card waiting on the owner.
    Ask { ask: AskCard },
}

/// One option of a persona's choice.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CardOption {
    pub value: String,
    pub label: String,
}

/// One series of a chart.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChartSeries {
    pub name: String,
    pub values: Vec<f64>,
}

/// One field of a form: `options` is a picker's, `toggle` an on/off, otherwise text with its placeholder.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FormField {
    pub name: String,
    pub label: String,
    pub toggle: bool,
    pub options: Vec<String>,
    pub placeholder: String,
}

/// What kind of card waits on the owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AskKind {
    /// An agent's or a persona's approval.
    Approval,
    /// A command to run.
    Run,
    /// A masked secret, behind Face ID.
    Secret,
    /// A config change.
    Config,
    /// cooee's own proposal.
    Proposal,
    /// A pick of a thread.
    Thread,
}

/// A button on an [`AskCard`]; `face_id` when answering with it takes Face ID.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AskOption {
    pub id: String,
    pub label: String,
    /// `allow_once`, `allow_always`, `reject_once`, `reject_always`, or empty.
    pub kind: String,
    pub face_id: bool,
}

/// A card waiting on the owner, whatever its kind: `detail` is its body (the subject for an approval, the command
/// for a run card, the secret's name, the diff for a config change, a proposal's or thread pick's detail).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AskCard {
    pub kind: AskKind,
    pub item: u64,
    pub title: String,
    pub detail: String,
    pub options: Vec<AskOption>,
    /// No one has answered it yet.
    pub waits: bool,
    pub picked: Option<String>,
    /// Its line once settled, or why it can't be answered.
    pub status: Option<String>,
    pub failed: bool,
    pub said: Option<String>,
    pub folder: Option<String>,
    pub why: Option<String>,
    pub paths: Vec<String>,
    /// A persona's own request, in words.
    pub sentence: Option<String>,
    /// It names a path outside the persona's space.
    pub outside: bool,
}

impl CardView {
    /// The card Swift draws for `card`; `answered` is the line a persona's card shows once answered.
    pub(crate) fn new(card: &ChatCard, answered: Option<String>) -> Self {
        match card {
            ChatCard::Prose { markdown } => Self::Prose {
                markdown: markdown.clone(),
            },
            ChatCard::Choice(c) => Self::Choice {
                question: c.question.clone(),
                options: c
                    .options
                    .iter()
                    .map(|o| CardOption {
                        value: o.value.clone(),
                        label: o.label.clone(),
                    })
                    .collect(),
                recommended: c.recommended.clone(),
                other: c.other.clone(),
                answered,
            },
            ChatCard::Table(t) => Self::Table {
                title: t.title.clone(),
                columns: t.columns.clone(),
                rows: t.rows.clone(),
            },
            ChatCard::Chart(c) => Self::Chart {
                title: c.title.clone(),
                kind: c.chart,
                x: c.x.clone(),
                series: c
                    .series
                    .iter()
                    .map(|s| ChartSeries {
                        name: s.name.clone(),
                        values: s.values.clone(),
                    })
                    .collect(),
            },
            ChatCard::Form(f) => Self::Form {
                title: f.title.clone(),
                fields: f.fields.iter().map(field).collect(),
                submit: f.submit.clone(),
                answered,
            },
            _ => Self::Ask {
                ask: AskCard::new(card),
            },
        }
    }
}

fn field(f: &cooee_proto::Field) -> FormField {
    let (toggle, options, placeholder) = match &f.input {
        Input::Text { placeholder } => (false, vec![], placeholder.clone()),
        Input::Toggle => (true, vec![], String::new()),
        Input::Picker { options } => (false, options.clone(), String::new()),
    };
    FormField {
        name: f.name.clone(),
        label: f.label.clone(),
        toggle,
        options,
        placeholder,
    }
}

/// The parts every ask kind may carry.
#[derive(Default)]
struct Parts {
    folder: Option<String>,
    why: Option<String>,
    paths: Vec<String>,
    sentence: Option<String>,
    outside: bool,
}

impl AskCard {
    fn new(card: &ChatCard) -> Self {
        let (kind, detail, parts) = Self::parts(card);
        let empty = Asked {
            item: 0,
            title: String::new(),
            options: vec![],
            face_id: vec![],
            waits: false,
            picked: None,
            status: None,
            failed: false,
            row: None,
            said: None,
        };
        let ask = card.ask().unwrap_or(&empty);
        Self {
            kind,
            item: ask.item,
            title: ask.title.clone(),
            detail,
            options: ask
                .options
                .iter()
                .map(|o| AskOption {
                    id: o.id.clone(),
                    label: o.name.clone(),
                    kind: o.kind.clone(),
                    face_id: ask.face_id.contains(&o.id),
                })
                .collect(),
            waits: ask.waits,
            picked: ask.picked.clone(),
            status: ask.status.clone(),
            failed: ask.failed,
            said: ask.said.clone(),
            folder: parts.folder,
            why: parts.why,
            paths: parts.paths,
            sentence: parts.sentence,
            outside: parts.outside,
        }
    }

    fn parts(card: &ChatCard) -> (AskKind, String, Parts) {
        match card {
            ChatCard::Approval {
                persona,
                subject,
                folder,
                why,
                paths,
                outside,
                ..
            } => (
                AskKind::Approval,
                subject.clone(),
                Parts {
                    folder: folder.clone(),
                    why: why.clone(),
                    paths: paths.clone(),
                    sentence: persona.as_ref().map(|p| p.sentence.clone()),
                    outside: *outside,
                },
            ),
            ChatCard::Run {
                command,
                folder,
                why,
                paths,
                ..
            } => (
                AskKind::Run,
                command.clone(),
                Parts {
                    folder: folder.clone(),
                    why: why.clone(),
                    paths: paths.clone(),
                    ..Parts::default()
                },
            ),
            ChatCard::Secret { name, .. } => (AskKind::Secret, name.clone(), Parts::default()),
            ChatCard::Config { diff, .. } => (AskKind::Config, diff.clone(), Parts::default()),
            ChatCard::Thread { detail, .. } => (AskKind::Thread, detail.clone(), Parts::default()),
            _ => (
                AskKind::Proposal,
                match card {
                    ChatCard::Proposal { detail, .. } => detail.clone(),
                    _ => String::new(),
                },
                Parts::default(),
            ),
        }
    }
}
