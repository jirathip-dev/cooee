use std::collections::HashSet;

use serde_json::Value;

use super::Kit;
use crate::{ChatCard, Choice, Form, Input};

const TEXT: usize = 2_000;
const MAX: usize = 32_000;

/// What a `show` call came to: drawn, refused once with what to fix, stored as plain text, or not read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(missing_docs, reason = "the enum's line names each variant in order")]
pub enum Shown {
    Drawn,
    Again(String),
    Plain,
    Spent,
}

/// Why a persona's card was refused, and the text it wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// What to fix, one line each.
    pub why: Vec<String>,
    text: String,
}

impl Refusal {
    fn new(text: &str, why: Vec<String>) -> Self {
        Self {
            why,
            text: text.to_owned(),
        }
    }

    /// What the persona is told: what to fix.
    #[must_use]
    pub fn say(&self) -> String {
        format!(
            "Your card was refused; fix this and call show once more:\n- {}",
            self.why.join("\n- ")
        )
    }

    /// What the owner reads instead: the card's words, else the text as written.
    #[must_use]
    pub fn plain(&self) -> ChatCard {
        let mut words = Vec::new();
        if let Ok(v) = serde_json::from_str::<Value>(&self.text) {
            strings(&v, &mut words);
        }
        let markdown = if words.is_empty() {
            self.text.trim().to_owned()
        } else {
            words.join("\n")
        };
        ChatCard::Prose { markdown }
    }
}

fn strings(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => o
            .iter()
            .filter(|(k, _)| {
                !matches!(
                    k.as_str(),
                    "kind" | "value" | "recommended" | "chart" | "type" | "name"
                )
            })
            .for_each(|(_, v)| strings(v, out)),
        Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        Value::String(s) if !s.trim().is_empty() => out.push(s.trim().to_owned()),
        _ => {}
    }
}

/// `text` as a card under `kit`, or what to fix.
pub fn read(kit: Kit, text: &str) -> Result<ChatCard, Refusal> {
    if text.len() > MAX {
        return Err(Refusal::new(
            text,
            vec![format!("a card is at most {MAX} bytes")],
        ));
    }
    let card: ChatCard = serde_json::from_str(text)
        .map_err(|e| Refusal::new(text, vec![format!("not a card: {e}")]))?;
    let mut why = Vec::new();
    if !kit.sends(card.kind()) {
        let kinds: Vec<String> = kit
            .kinds
            .iter()
            .filter_map(|k| serde_json::to_value(k).ok())
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect();
        why.push(format!("your cards are {}", kinds.join(", ")));
    } else if let (Ok(given), Ok(all)) = (
        serde_json::from_str(text),
        serde_json::to_value(filled(card.clone())),
    ) {
        extra(&given, &all, &mut why);
    }
    match &card {
        ChatCard::Prose { markdown } if markdown.trim().is_empty() => {
            why.push("a prose card says something".to_owned());
        }
        ChatCard::Choice(c) => choice(c, &mut why),
        ChatCard::Table(t) => {
            if t.columns.is_empty() {
                why.push("a table has columns".to_owned());
            }
            if t.rows.iter().any(|r| r.len() != t.columns.len()) {
                why.push("each row has a cell per column".to_owned());
            }
        }
        ChatCard::Chart(c) => {
            if c.x.is_empty() || c.series.is_empty() {
                why.push("a chart has x labels and a series".to_owned());
            }
            if c.series.iter().any(|s| s.values.len() != c.x.len()) {
                why.push("each series has a value per x label".to_owned());
            }
        }
        ChatCard::Form(f) => form(f, &mut why),
        _ => {}
    }
    if why.is_empty() {
        Ok(card)
    } else {
        Err(Refusal::new(text, why))
    }
}

fn filled(mut card: ChatCard) -> ChatCard {
    let set = || "set".to_owned();
    match &mut card {
        ChatCard::Choice(c) => {
            c.recommended = Some(set());
            c.other = Some(set());
        }
        ChatCard::Table(t) => t.title = set(),
        ChatCard::Chart(c) => c.title = set(),
        ChatCard::Form(f) => {
            f.title = set();
            for x in &mut f.fields {
                if let Input::Text { placeholder } = &mut x.input {
                    *placeholder = set();
                }
            }
        }
        _ => {}
    }
    card
}

fn extra(given: &Value, all: &Value, why: &mut Vec<String>) {
    match (given, all) {
        (Value::Object(given), Value::Object(all)) => {
            for (k, v) in given {
                match all.get(k) {
                    Some(all) => extra(v, all, why),
                    None => why.push(format!("a card has no `{k}` there")),
                }
            }
        }
        (Value::Array(given), Value::Array(all)) => {
            for (given, all) in given.iter().zip(all) {
                extra(given, all, why);
            }
        }
        (Value::Array(_), Value::Object(_)) => {
            why.push("a card has an object with named keys there, not a list".to_owned());
        }
        (Value::Object(_), _) => why.push("a card has no object there".to_owned()),
        _ => {}
    }
}

fn unique<'a>(names: impl IntoIterator<Item = &'a str>) -> bool {
    let mut seen = HashSet::new();
    names.into_iter().all(|n| seen.insert(n))
}

fn choice(c: &Choice, why: &mut Vec<String>) {
    if c.question.trim().is_empty() {
        why.push("a choice asks a question".to_owned());
    }
    if !(2..=4).contains(&c.options.len()) {
        why.push("a choice has 2 to 4 options".to_owned());
    }
    if !unique(c.options.iter().map(|o| o.value.as_str())) {
        why.push("each option's value is its own".to_owned());
    }
    if c.options.iter().any(|o| o.label.trim().is_empty()) {
        why.push("each option has a label".to_owned());
    }
    if let Some(r) = &c.recommended
        && !c.options.iter().any(|o| &o.value == r)
    {
        why.push(format!("recommended {r:?} is none of the options' values"));
    }
}

fn form(f: &Form, why: &mut Vec<String>) {
    if f.fields.is_empty() || f.submit.trim().is_empty() {
        why.push("a form has fields and a submit label".to_owned());
    }
    if !unique(f.fields.iter().map(|x| x.name.as_str())) {
        why.push("each field's name is its own".to_owned());
    }
    let empty =
        |x: &&crate::Field| matches!(&x.input, Input::Picker { options } if options.is_empty());
    if let Some(x) = f.fields.iter().find(empty) {
        why.push(format!("picker {} has options", x.name));
    }
}

pub(super) fn fits(text: &str) -> bool {
    text.chars().count() <= TEXT
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::show::kit;

    #[test]
    fn a_good_card_reads_and_a_bad_one_lists_what_to_fix() {
        let show = kit("show").unwrap();
        let good = r#"{"kind": "choice", "question": "Ship?", "recommended": "y",
            "options": [{"value": "y", "label": "Ship it"}, {"value": "n", "label": "Hold"}]}"#;
        assert!(matches!(read(show, good), Ok(ChatCard::Choice(_))));
        let bad = r#"{"kind": "choice", "question": "Ship?", "recommended": "z",
            "options": [{"value": "y", "label": "Ship it"}]}"#;
        let no = read(show, bad).unwrap_err();
        assert_eq!(no.why.len(), 2, "{no:?}");
        assert!(no.say().contains("2 to 4 options"));
        assert_eq!(
            no.plain(),
            ChatCard::Prose {
                markdown: "Ship?\nShip it".to_owned()
            }
        );
        let form = r#"{"kind": "form", "fields": [{"name": "a", "label": "A", "input": {"type": "toggle"}}], "submit": "Go"}"#;
        assert!(
            read(show, form)
                .unwrap_err()
                .say()
                .contains("your cards are")
        );
        assert!(read(kit("ask").unwrap(), form).is_ok());
        let secret = r#"{"kind": "secret", "item": 1, "title": "t", "options": [], "name": "K"}"#;
        assert!(read(kit("ask").unwrap(), secret).is_err());
    }

    #[test]
    fn a_misspelt_key_is_sent_back_though_a_chat_ignores_it() {
        let ask = kit("ask").unwrap();
        let choice = r#"{"kind": "choice", "question": "Ship?", "recomended": "y", "recommended": null,
            "options": [{"value": "y", "label": "Yes", "hint": "now"}, {"value": "n", "label": "No"}]}"#;
        assert!(serde_json::from_str::<ChatCard>(choice).is_ok());
        let said = read(ask, choice).unwrap_err().say();
        assert!(said.contains("`recomended`") && said.contains("`hint`"));
        let form = r#"{"kind": "form", "submit": "Go", "title": "", "fields": [
            {"name": "a", "label": "A", "input": {"type": "toggle", "option": ["x"]}}]}"#;
        assert_eq!(read(ask, form).unwrap_err().why.len(), 1);
        for bad in [
            r#"{"kind": "form", "submit": "Go", "fields": [["a", "A", {"type": "text", "typo": 1}]]}"#,
            r#"{"kind": "form", "submit": "Go", "fields": [{"name": "a", "label": "A", "input": ["toggle"]}]}"#,
            r#"{"kind": "chart", "chart": {"bar": null}, "x": ["a"], "series": [{"name": "s", "values": [1]}]}"#,
            r#"["prose", "hi"]"#,
        ] {
            assert!(serde_json::from_str::<ChatCard>(bad).is_ok(), "{bad}");
            assert_eq!(read(ask, bad).unwrap_err().why.len(), 1, "{bad}");
        }
    }

    #[test]
    fn a_blank_key_passes_only_where_the_card_has_it() {
        let ask = kit("ask").unwrap();
        let choice = |keys: &str| {
            format!(
                r#"{{"kind": "choice", "question": "Ship?", {keys},
                "options": [{{"value": "y", "label": "Yes"}}, {{"value": "n", "label": "No"}}]}}"#
            )
        };
        let table =
            |key: &str| format!(r#"{{"kind": "table", {key}, "columns": ["a"], "rows": [["1"]]}}"#);
        let chart = |key: &str| {
            format!(
                r#"{{"kind": "chart", {key}, "chart": "bar", "x": ["a"], "series": [{{"name": "s", "values": [1]}}]}}"#
            )
        };
        let form = |title: &str, input: &str| {
            format!(
                r#"{{"kind": "form", {title}, "submit": "Go", "fields": [{{"name": "a", "label": "A", "input": {input}}}]}}"#
            )
        };
        let (title, text) = (r#""title": """#, r#"{"type": "text", "placeholder": ""}"#);
        for good in [
            choice(r#""recommended": null, "other": null"#),
            table(title),
            chart(title),
            form(title, text),
        ] {
            assert!(read(ask, &good).is_ok(), "{good}");
        }
        let toggle = r#"{"type": "toggle", "placeholder": ""}"#;
        for (bad, key) in [
            (choice(r#""recomended": null"#), "recomended"),
            (choice(title), "title"),
            (table(r#""titel": """#), "titel"),
            (table(r#""notes": []"#), "notes"),
            (chart(r#""titel": """#), "titel"),
            (form(title, toggle), "placeholder"),
        ] {
            let why = read(ask, &bad).unwrap_err().why;
            assert_eq!(why, [format!("a card has no `{key}` there")], "{bad}");
        }
    }

    #[test]
    fn tables_and_charts_are_checked_cell_by_cell() {
        let show = kit("show").unwrap();
        let table = r#"{"kind": "table", "columns": ["a", "b"], "rows": [["1"]]}"#;
        assert!(read(show, table).is_err());
        let chart = r#"{"kind": "chart", "chart": "bar", "x": ["q1", "q2"], "series": [{"name": "rev", "values": [1, 2]}]}"#;
        assert!(read(show, chart).is_ok());
        assert_eq!(
            read(show, "not json").unwrap_err().plain(),
            ChatCard::Prose {
                markdown: "not json".to_owned()
            }
        );
    }
}
