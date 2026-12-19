//! A thread's settings: title, archive, mute, model and effort, the session's mode, its folder and its agent.

use cooee_core::{Item, Summary, api::SessionSetReply, shed_proto::Applied};
use serde_json::json;

use crate::{
    support::{Cooee, FakeShed, scratch, version},
    threads::{chat, create, eventually, item, page, yours},
};

fn row(cooee: &Cooee, id: &str) -> Summary {
    let list: Vec<Summary> = cooee.typed("/threads");
    list.into_iter().find(|r| r.id == id).expect("listed")
}

#[test]
fn a_threads_title_archive_and_mute_show_on_its_row() {
    let (cooee, _shed) = chat("api-meta-row");
    let id = create(&cooee, "rename me");
    let post = |what: &str, body: serde_json::Value| {
        let r = cooee.send("POST", &format!("/threads/{id}/{what}"), &[], &body);
        assert_eq!(r.status, 200, "{what}: {}", r.text());
    };
    post("title", json!({ "title": "Renamed" }));
    eventually(|| row(&cooee, &id).title == "Renamed");
    post("archive", json!({ "on": true }));
    assert!(row(&cooee, &id).archived);
    post("archive", json!({ "on": false }));
    assert!(!row(&cooee, &id).archived);
    post("mute", json!({ "until": u64::MAX / 2 }));
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/archive"),
        &[],
        &json!({ "on": "yes" }),
    );
    assert_eq!(r.status, 400, "a body that isn't the type: {}", r.text());
}

#[test]
fn the_model_and_the_sessions_mode_change_typed() {
    let (cooee, _shed) = chat("api-meta-model");
    let id = create(&cooee, "pick");
    item(&cooee, &id, |i| yours(i, "pick"));
    let picked: Item = cooee.post(&format!("/threads/{id}/model"), &json!({ "model": "big" }));
    assert!(picked.id > 0, "{picked:?}");
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/model"),
        &[],
        &json!({ "effort": "ludicrous" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let set: SessionSetReply = cooee.post(&format!("/threads/{id}/set"), &json!({ "mode": "ask" }));
    assert_eq!(set.applied, Applied::Live);
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/set"),
        &[],
        &json!({ "mode": "sideways" }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let r = cooee.send("POST", &format!("/threads/{id}/set"), &[], &json!({}));
    assert_eq!(r.status, 400, "set needs an effort or a mode: {}", r.text());
}

#[test]
fn a_thread_moves_folder_only_between_turns_and_refuses_an_agent_shed_lacks() {
    let dir = scratch("api-meta-relaunch");
    let shed = FakeShed::start(&dir.join("shed"), version());
    let two = json!([
        { "id": "fake-acp", "version": "1.0.0", "distribution": "npx", "cmd": ["fake-acp"] },
        { "id": "other-acp", "version": "1.0.0", "distribution": "npx", "cmd": ["other-acp"] },
    ]);
    std::fs::write(shed.dir.join("agents.json"), two.to_string()).unwrap();
    shed.acp();
    let cooee = Cooee::start(&dir, &shed.dir, "");
    let id = create(&cooee, "move");
    eventually(|| page(&cooee, &id).turn.state == "working");
    let other = cooee.config.with_file_name("root/other");
    std::fs::create_dir_all(&other).unwrap();
    let r = cooee.send(
        "POST",
        &format!("/threads/{id}/folder"),
        &[],
        &json!({ "folder": other }),
    );
    assert_eq!(r.status, 400, "a move mid-turn would lose it: {}", r.text());
    assert!(r.text().contains("a turn is under way"), "{}", r.text());
    let switch = |agent: &str| {
        let r = cooee.send(
            "POST",
            &format!("/threads/{id}/agent"),
            &[],
            &json!({ "agent": agent }),
        );
        (r.status, r.text())
    };
    let (status, said) = switch("other-acp");
    assert_eq!(status, 400, "{said}");
    assert!(said.contains("a turn is under way"), "{said}");
    shed.reply(&id, "done");
    eventually(|| page(&cooee, &id).turn.state != "working");
    let moved: Item = cooee.post(
        &format!("/threads/{id}/folder"),
        &json!({ "folder": other }),
    );
    assert!(moved.id > 0);
    eventually(|| row(&cooee, &id).folder.ends_with("other"));
    let (status, said) = switch("nope-acp");
    assert_eq!(status, 400, "{said}");
    assert!(said.contains("no agent nope-acp"), "{said}");
    let (status, said) = switch("fake-acp");
    assert_eq!(status, 400, "{said}");
    assert!(said.contains("already runs on fake-acp"), "{said}");
    let (status, said) = switch("other-acp");
    assert_eq!(status, 200, "{said}");
    eventually(|| row(&cooee, &id).agent == "other-acp");
}
