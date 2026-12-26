use cooee_proto::api::{RoutineRow, SkillRow};
use cooee_proto::memory::Note;

use super::*;

fn row(id: &str, efforts: &[&str], sign_in: AccountSignIn) -> AgentRow {
    AgentRow {
        id: id.into(),
        name: Some(id.to_uppercase()),
        efforts: efforts.iter().map(|e| (*e).to_owned()).collect(),
        sign_in: Some(sign_in),
        ..AgentRow::default()
    }
}

fn list(agent: &str, account: &str, seen: u64, model: &str) -> ModelList {
    ModelList {
        agent: agent.into(),
        account: account.into(),
        seen,
        models: vec![[model.to_lowercase(), model.to_owned()]],
        ..ModelList::default()
    }
}

fn bot(id: &str, agent: &str, account: Option<&str>) -> Agent {
    Agent {
        id: id.into(),
        name: id.into(),
        agent: agent.into(),
        account: account.map(str::to_owned),
        model: "opus".into(),
        effort: "high".into(),
        ..Agent::default()
    }
}

fn edit(persona: Agent, agents: &[AgentRow], lists: &[ModelList]) -> BotSheet {
    let panel = PersonaPanel {
        persona,
        ..PersonaPanel::default()
    };
    BotSheet::edit(&panel, agents, lists)
}

fn note() -> Note {
    serde_json::from_str(r#"{"id":"n1","text":"Likes tea","by":"owner","at":1}"#).unwrap()
}

#[test]
fn five_birds_in_four_named_colours_are_offered_and_each_saves_what_it_shows() {
    let mut looks = HashSet::new();
    for first in bird_choices("ada", Some("bird-galah-0".into())).birds {
        let colors = bird_choices("ada", Some(first.avatar)).colors;
        for c in &colors {
            let now = bird_choices("ada", Some(c.avatar.clone()));
            let on = now.colors.iter().find(|n| n.picked).unwrap();
            assert_eq!((on.bird, &on.color), (c.bird, &c.color));
            assert_eq!(now.birds.iter().filter(|b| b.picked).count(), 1);
            assert_eq!(PersonaBird::of(Some(&c.avatar), "ada"), c.bird);
            looks.insert(c.bird);
        }
    }
    assert_eq!(looks.len(), 20);
}

#[test]
fn a_bird_no_longer_offered_is_kept_until_another_is_picked() {
    for (avatar, said) in [
        ("bird-magpie-1", "Keeps its Magpie until you pick a bird."),
        ("bird-lorikeet", "Keeps its Lorikeet until you pick a bird."),
        (
            "https://x/a.png",
            "Keeps its own picture until you pick a bird.",
        ),
    ] {
        let shown = bird_choices("ada", Some(avatar.into()));
        assert_eq!(shown.keeps.as_deref(), Some(said));
        assert!(shown.colors.is_empty() && shown.birds.iter().all(|b| !b.picked));
    }
    let none = bird_choices("ada", None);
    assert_eq!((none.keeps, none.colors.len()), (None, 4));
}

#[test]
fn chief_picks_among_the_galahs_colours_only() {
    let shown = bird_choices("chief", Some("bird-budgie-3".into()));
    assert_eq!((shown.birds.len(), shown.colors.len()), (1, 4));
    assert!(shown.colors[3].picked);
    let all = shown.birds.iter().chain(&shown.colors);
    assert!(all.clone().all(|b| b.name == "Galah"));
}

#[test]
fn a_bot_keeps_its_own_account_and_a_signed_out_agent_is_not_swapped() {
    let agents = [
        row("claude", &["low", "high"], AccountSignIn::SignedOut),
        row("codex", &["low"], AccountSignIn::Ready),
    ];
    let lists = [
        list("claude", "", 1, "Old"),
        list("claude", "auto", 2, "Opus"),
        list("codex", "", 1, "Luna"),
    ];
    let sheet = edit(bot("ada", "claude", Some("work")), &agents, &lists);
    let titles: Vec<_> = sheet.plans.iter().map(|p| p.title.as_str()).collect();
    assert_eq!(titles, ["CLAUDE", "CLAUDE · work", "CODEX"]);
    let usable: Vec<_> = sheet.plans.iter().map(|p| p.usable).collect();
    assert_eq!(usable, [false, false, true]);
    assert_eq!(sheet.draft.account.as_deref(), Some("work"));
    assert_eq!(model_label(&sheet.draft, &sheet.plans), "Opus");
    assert!(has_model(&sheet.draft, &sheet.plans[1], "opus"));
    assert!(!has_model(&sheet.draft, &sheet.plans[0], "opus"));
}

#[test]
fn a_model_on_another_agent_drops_an_effort_it_cannot_take() {
    let agents = [
        row("claude", &["low", "high"], AccountSignIn::Ready),
        row("codex", &["low"], AccountSignIn::Ready),
    ];
    let sheet = edit(bot("ada", "claude", Some("auto")), &agents, &[]);
    let same = pick_model(sheet.draft.clone(), &sheet.plans[0], String::new());
    assert_eq!(
        (same.account.as_deref(), same.effort.as_str()),
        (Some("auto"), "high")
    );
    assert_eq!(model_label(&same, &sheet.plans), "CLAUDE");
    let other = pick_model(same, &sheet.plans[1], "luna".into());
    assert_eq!((other.agent.as_str(), other.effort.as_str()), ("codex", ""));
    assert_eq!(effort_choices(&other, &sheet.plans), ["", "low"]);
    assert_eq!(model_label(&other, &sheet.plans), "luna");
}

#[test]
fn an_effort_no_longer_offered_stays_to_be_seen() {
    let agents = [row("claude", &["low"], AccountSignIn::Ready)];
    let sheet = edit(bot("ada", "claude", None), &agents, &[]);
    assert_eq!(
        effort_choices(&sheet.draft, &sheet.plans),
        ["", "high", "low"]
    );
    let said = ["", "high", "xhigh"].map(effort_label);
    assert_eq!(said, ["Default", "High", "Extra high"]);
}

#[test]
fn a_new_bot_starts_like_chief_with_a_bird_no_bot_has() {
    let agents = [
        row("codex", &[], AccountSignIn::Ready),
        row("claude", &["high"], AccountSignIn::Ready),
    ];
    let mut chief = bot("chief", "claude", Some("work"));
    chief.avatar = Some("bird-galah-1".into());
    let mut ada = bot("ada", "codex", None);
    ada.avatar = Some("bird-budgie-0".into());
    let new = BotSheet::blank(&[chief.clone(), ada], &agents, &[]);
    assert_eq!(new.draft.avatar.as_deref(), Some("bird-wren-0"));
    assert_eq!(new.draft.seat(), ("claude", Some("work"), "opus", "high"));
    assert!(!bot_ready(&new.draft), "it needs a name");

    let out = [
        agents[0].clone(),
        row("claude", &[], AccountSignIn::SignedOut),
    ];
    let new = BotSheet::blank(&[chief.clone()], &out, &[]);
    assert_eq!(new.draft.seat(), ("codex", None, "", ""));
    let none = BotSheet::blank(&[chief], &out[1..], &[]).draft;
    let named = BotDraft {
        name: "Scout".into(),
        ..none
    };
    assert!(!bot_ready(&named), "it needs an agent that is signed in");
}

#[test]
fn removing_a_bot_says_what_goes_and_chief_cannot_be() {
    let mut panel = PersonaPanel {
        persona: bot("ada", "claude", None),
        ..PersonaPanel::default()
    };
    let said = |p: &PersonaPanel| removal(p).unwrap_or_default();
    let stays = "Its chats stay. You can’t undo this.";
    assert_eq!(said(&panel), format!("Its rules go with it. {stays}"));
    panel.routines = vec![RoutineRow::default(); 2];
    panel.notes = vec![note()];
    panel.skills = vec![SkillRow::default()];
    assert_eq!(
        said(&panel),
        format!("Its 2 routines, 1 note, 1 skill and rules go with it. {stays}")
    );
    panel.persona.id = "chief".into();
    assert_eq!(removal(&panel), None);
}
