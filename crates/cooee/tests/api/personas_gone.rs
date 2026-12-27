use std::{
    fs::{self, Permissions},
    os::unix::fs::PermissionsExt,
    thread,
};

use cooee_core::{
    Summary,
    agents::{self, Agent},
    api::{Created, PersonaPanel, Said},
    routines::Routine,
};
use serde_json::{Value, json};

use super::personas::{ada, chief};
use super::threads::eventually;
use crate::{
    served,
    support::{Cooee, Reply},
};

fn own(id: &str, bot: &str) -> String {
    let who = format!(
        "{{ agent = \"fake-acp\", account = \"\", profile = \"{bot}\", folder = \"/\", model = \"\", effort = \"\" }}"
    );
    routine(id, &format!("{{ in = \"new_thread\", who = {who} }}"))
}

fn routine(id: &str, place: &str) -> String {
    format!(
        "[[routine]]\nid = \"{id}\"\nname = \"Bell\"\nprompt = \"Look.\"\nplace = {place}\nwebhook = {{ secret = \"X\" }}\n"
    )
}

fn write(cooee: &Cooee, routines: &str) {
    fs::write(cooee.config.with_file_name("routines.toml"), routines).unwrap();
}

fn ids(cooee: &Cooee) -> Vec<String> {
    let all: Vec<Routine> = cooee.typed("/routines");
    all.into_iter().map(|r| r.id).collect()
}

fn remove(cooee: &Cooee, bot: &str) -> Reply {
    cooee.send("DELETE", &format!("/personas/{bot}"), &[], &json!({}))
}

fn seat(cooee: &Cooee, room: &str, bot: &str) -> Option<String> {
    let files = fs::read_dir(cooee.data.join("threads")).ok()?.flatten();
    let mut all = files.filter_map(|f| serde_json::from_slice(&fs::read(f.path()).ok()?).ok());
    all.find_map(|v: Value| {
        let of = |key: &str| v.get("thread")?.get(key)?.as_str().map(str::to_owned);
        (of("room")? == room && of("profile")? == bot).then(|| of("id"))?
    })
}

#[test]
fn a_removed_bot_takes_its_routines_and_chief_stays() {
    let (cooee, _shed) = served("api-persona-gone", "");
    ada(&cooee);
    chief(&cooee);
    write(&cooee, &(own("r-1", "ada") + &own("r-2", "chief")));
    let panel: PersonaPanel = cooee.typed("/personas/ada/panel");
    assert_eq!(panel.routines.len(), 1);
    let kept = remove(&cooee, "chief");
    assert_eq!(kept.status, 400);
    assert!(
        kept.text().contains("Chief can't be deleted"),
        "{}",
        kept.text()
    );
    assert_eq!(ids(&cooee), ["r-1", "r-2"]);
    let r = remove(&cooee, "ada");
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(ids(&cooee), ["r-2"]);
}

#[test]
fn a_removed_bot_takes_the_routines_it_made_in_a_group() {
    let (cooee, shed) = served("api-persona-gone-group", "");
    shed.acp();
    ada(&cooee);
    let _: Agent = cooee.post("/personas", &json!({ "name": "Bo", "agent": "fake-acp" }));
    let new = json!({ "members": ["ada", "bo"], "random_id": "room-1" });
    let room = cooee.post::<_, Created>("/rooms", &new).id;
    let sent = json!({ "text": "@ada hello", "random_id": "s1" });
    let r = cooee.send("POST", &format!("/threads/{room}/send"), &[], &sent);
    assert_eq!(r.status, 200, "{}", r.text());
    eventually(|| seat(&cooee, &room, "ada").is_some());
    let chat = seat(&cooee, &room, "ada").unwrap();
    let here = format!("{{ in = \"chat\", thread = \"{chat}\" }}");
    write(&cooee, &(routine("r-1", &here) + &own("r-2", "bo")));

    let panel: PersonaPanel = cooee.typed("/personas/ada/panel");
    let shown: Vec<&str> = panel.routines.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(shown, ["r-1"]);
    let r = remove(&cooee, "ada");
    assert_eq!(r.status, 200, "{}", r.text());
    assert_eq!(ids(&cooee), ["r-2"]);
}

#[test]
fn a_removed_bots_chat_never_goes_to_the_next_bot() {
    let (cooee, shed) = served("api-persona-gone-chat", "");
    shed.acp();
    let make = |name: &str| -> Agent {
        cooee.post("/personas", &json!({ "name": name, "agent": "fake-acp" }))
    };
    let parrot = make("นกแก้ว");
    let start =
        json!({ "agent": "fake-acp", "text": "hi", "random_id": "c1", "profile": parrot.id });
    let chat = cooee.post::<_, Created>("/threads", &start).id;
    let whose = || {
        let all: Vec<Summary> = cooee.typed("/threads");
        let row = all.into_iter().find(|t| t.id == chat).expect("the chat");
        (row.persona, row.persona_name)
    };
    assert_eq!(whose(), (parrot.id.clone(), parrot.name));
    assert_eq!(remove(&cooee, &parrot.id).status, 200);
    let crow = make("กา");
    assert_ne!(crow.id, parrot.id);
    assert_eq!(whose(), (String::new(), String::new()));
}

#[test]
fn a_removal_that_fails_keeps_the_bot_and_can_be_tried_again() {
    let (cooee, _shed) = served("api-persona-gone-retry", "");
    ada(&cooee);
    write(&cooee, &(own("r-1", "ada") + &own("r-2", "ada")));
    let folder = cooee.config.parent().unwrap();
    let was = fs::metadata(folder).unwrap().permissions();
    fs::set_permissions(folder, Permissions::from_mode(0o555)).unwrap();
    let failed = remove(&cooee, "ada");
    fs::set_permissions(folder, was).unwrap();
    assert_eq!(failed.status, 400, "{}", failed.text());
    assert_eq!(cooee.typed::<Agent>("/personas/ada").name, "Ada");
    assert_eq!(ids(&cooee), ["r-1", "r-2"]);
    let r = remove(&cooee, "ada");
    assert_eq!(r.typed::<Said>().text, "deleted");
    assert_eq!(ids(&cooee), Vec::<String>::new());
    assert_eq!(cooee.get("/personas/ada").status, 400);
}

#[test]
fn a_bot_whose_folder_cannot_be_deleted_keeps_its_routines() {
    let (cooee, _shed) = served("api-persona-gone-locked", "");
    ada(&cooee);
    write(&cooee, &own("r-1", "ada"));
    let folder = cooee.config.with_file_name("agents/ada");
    fs::set_permissions(&folder, Permissions::from_mode(0o555)).unwrap();
    let failed = remove(&cooee, "ada");
    fs::set_permissions(&folder, Permissions::from_mode(0o755)).unwrap();
    assert_eq!(failed.status, 400, "{}", failed.text());
    assert_eq!(cooee.typed::<Agent>("/personas/ada").name, "Ada");
    assert_eq!(ids(&cooee), ["r-1"]);
    assert_eq!(remove(&cooee, "ada").status, 200);
    assert_eq!(ids(&cooee), Vec::<String>::new());
}

#[test]
fn a_removal_refused_because_the_bot_went_away_keeps_its_routines() {
    let (cooee, _shed) = served("api-persona-gone-race", "");
    ada(&cooee);
    write(&cooee, &own("r-1", "ada"));
    let config = cooee.config.parent().unwrap();
    let live = config.join("agents/ada");
    let held = agents::hold(config, "ada").unwrap();
    thread::scope(|s| {
        let removal = s.spawn(|| remove(&cooee, "ada"));
        for _ in 0..50 {
            assert_eq!(ids(&cooee), ["r-1"]);
        }
        fs::rename(&live, config.join("away")).unwrap();
        drop(held);
        let refused = removal.join().unwrap();
        assert_eq!(refused.status, 400, "{}", refused.text());
    });
    assert_eq!(ids(&cooee), ["r-1"]);
    fs::rename(config.join("away"), &live).unwrap();
    assert_eq!(remove(&cooee, "ada").status, 200);
    assert_eq!(ids(&cooee), Vec::<String>::new());
}
