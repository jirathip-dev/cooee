use cooee_ffi::models::ChatAbout;
use cooee_proto::BirdSpecies;
use serde_json::json;

use super::*;

const AT: Clock = Clock {
    now_ms: 130_000,
    offset_min: 0,
};

fn thread(id: &str, persona: &str, state: &str, at: u64, unread: bool) -> serde_json::Value {
    json!({"id": id, "title": format!("{id} title"), "agent": "codex", "account": "", "profile": "",
        "persona": persona, "persona_name": persona.to_uppercase(), "persona_role": "", "folder": "/tmp",
        "state": state, "last": format!("{id} last"), "at": at, "unread": unread, "unseen": u8::from(unread),
        "archived": id == "old", "setup": false})
}

fn persona(id: &str, role: &str, pinned: bool, unread: usize) -> serde_json::Value {
    json!({"id": id, "name": id.to_uppercase(), "role": role, "pinned": pinned, "unread": unread,
        "character": "", "instructions": "", "folder": "", "agent": "codex", "model": "", "effort": "",
        "main": if id == "chief" { "c1" } else { "" }, "avatar": if id == "ana" { "bird-wren-1" } else { "" }})
}

fn home() -> Home {
    serde_json::from_value(json!({
        "threads": [
            thread("a1", "ana", "working", 50_000, true),
            thread("a2", "ana", "blocked", 10_000, false),
            thread("c1", "chief", "done", 70_000, false),
            thread("old", "ana", "done", 90_000, true),
        ],
        "personas": [persona("ana", "", true, 1), persona("chief", "chief", false, 0), persona("zed", "", false, 0)],
    }))
    .unwrap()
}

#[test]
fn rows_are_the_open_chats_newest_first_toned_by_state() {
    let s = Sidebar::new(&home(), AT);
    let ids: Vec<_> = s.rows.iter().map(|r| r.thread.as_str()).collect();
    assert_eq!(ids, ["c1", "a1", "a2"]);
    let a1 = &s.rows[1];
    assert_eq!(
        (a1.name.as_str(), a1.lane, a1.time.as_str()),
        ("ANA", Lane::Working, "0:00")
    );
    assert!(a1.unread);
    assert_eq!(a1.bird, BirdLook::new(BirdSpecies::Wren, 1));
}

#[test]
fn a_group_is_named_by_its_title_and_lists_its_bots_in_order() {
    let mut home = home();
    home.threads[2] =
        serde_json::from_value(json!({"id": "g", "title": "Friday trip", "state": "done",
        "members": ["zed", "ana", "gone"], "at": 80_000}))
        .unwrap();
    let row = &Sidebar::new(&home, AT).rows[0];
    let names: Vec<_> = row.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        (row.name.as_str(), names),
        ("Friday trip", vec!["ZED", "ANA", "gone"])
    );
}

#[test]
fn pinned_are_chief_first_then_pinned_personas_showing_their_busiest_lane() {
    let s = Sidebar::new(&home(), AT);
    let ids: Vec<_> = s.pinned.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["chief", "ana"]);
    assert!(s.pinned[0].chief && !s.pinned[0].unread);
    assert_eq!(s.pinned[0].thread.as_deref(), Some("c1"));
    assert_eq!(s.pinned[0].bird.species, BirdSpecies::Galah);
    let ana = &s.pinned[1];
    assert_eq!((ana.lane, ana.unread), (Lane::Needs, true));
    assert_eq!(ana.thread.as_deref(), Some("a1"));
}

#[cfg(target_os = "macos")]
#[test]
fn a_new_chat_starts_with_the_first_pinned_bot_then_any_bot() {
    use crate::features::home::pane::HomePane;

    let mut pane = HomePane::default();
    assert_eq!(pane.first_bot(), None);
    pane.problem = Some("offline".to_owned());
    pane.load(home(), AT);
    assert_eq!(pane.first_bot().as_deref(), Some("chief"));
    assert_eq!(pane.problem, None);
    pane.sidebar.pinned.clear();
    assert_eq!(pane.first_bot().as_deref(), Some("ana"));
}

#[test]
fn a_chat_s_menu_knows_its_bot_and_chief_is_never_unpinned() {
    let mut home = home();
    home.threads[0].muted = 9;
    let ana = ChatAbout::of(&home, "a1", 5).unwrap();
    assert_eq!(
        (ana.unread, ana.muted, ana.pinned),
        (true, true, Some(true))
    );
    assert!(
        !ChatAbout::of(&home, "a1", 9).unwrap().muted,
        "the mute ran out"
    );
    let chief = ChatAbout::of(&home, "c1", 5).unwrap();
    assert_eq!((chief.pinned, chief.bot.as_deref()), (None, Some("chief")));
    assert_eq!(ChatAbout::of(&home, "gone", 5), None);
}
