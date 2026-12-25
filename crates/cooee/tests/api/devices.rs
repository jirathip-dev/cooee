use cooee_core::{
    activity::Overview,
    api::{DeviceRow, PairAsked, PairInfo, PairRequest, Said},
};
use serde_json::json;

use crate::served;

#[test]
fn the_devices_list_marks_this_one_and_renames_and_removes_by_id() {
    let (cooee, _shed) = served("api-devices", "");
    let list: Vec<DeviceRow> = cooee.typed("/devices");
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list[0].me);
    let id = list[0].id.clone();
    let r = cooee.send(
        "POST",
        "/devices/rename",
        &[],
        &json!({ "id": id, "label": "  " }),
    );
    assert_eq!(r.status, 400, "{}", r.text());
    let long = "x".repeat(50);
    let said: Said = cooee.post("/devices/rename", &json!({ "id": id, "label": long }));
    assert_eq!(said.text.len(), 40, "trimmed to 40");
    let list: Vec<DeviceRow> = cooee.typed("/devices");
    assert_eq!(list[0].label, said.text);
    let r = cooee.send("POST", "/devices/remove", &[], &json!({ "id": "nope" }));
    assert_eq!(r.status, 404, "{}", r.text());
    let said: Said = cooee.post("/devices/remove", &json!({ "id": id }));
    assert_eq!(said.text, format!("removed {id}"));
    assert_eq!(cooee.get("/devices").status, 401, "it unpaired itself");
}

#[test]
fn the_pair_sheet_reads_the_host_and_a_new_devices_open_request() {
    let (cooee, _shed) = served("api-pair-info", "");
    let mine: PairInfo = cooee.typed("/pair");
    assert!(mine.paired && mine.request.is_none(), "{mine:?}");
    assert_eq!(mine.host, "127.0.0.1");
    let other = cooee.stranger();
    let theirs: PairInfo = other.typed("/pair");
    assert!(!theirs.paired && theirs.request.is_none());
    let asked: PairAsked = other.post("/pair/request", &json!({}));
    let info: PairInfo = other.typed(&format!("/pair?claim={}", asked.claim));
    match info.request {
        Some(PairRequest::Waiting { word, until }) => {
            assert_eq!(word, asked.word);
            assert!(until > 0);
        }
        other => panic!("{other:?}"),
    }
    let gone: PairInfo = other.typed("/pair?claim=nope");
    assert_eq!(gone.request, Some(PairRequest::Gone));
}

#[test]
fn alerts_need_a_token_and_the_glance_and_island_answer_typed() {
    let (cooee, _shed) = served("api-push", "");
    let none: Vec<String> = cooee.typed("/push/endpoints");
    assert_eq!(none, Vec::<String>::new());
    let r = cooee.send("POST", "/push/test", &[], &json!({}));
    assert_eq!(r.status, 400, "{}", r.text());
    assert!(r.text().contains("Alerts are off"), "{}", r.text());
    let r = cooee.send("POST", "/push/apns", &[], &json!({ "token": "not hex!" }));
    assert_eq!(r.status, 400, "{}", r.text());
    let token = "ab".repeat(32);
    let said: Said = cooee.post("/push/apns", &json!({ "token": token, "env": "sandbox" }));
    assert_eq!(said.text, "alerts on");
    let said: Said = cooee.post("/push/activity", &json!({ "token": token }));
    assert_eq!(said.text, "live activity on");
    let off = cooee.send("DELETE", "/push/activity", &[], &json!({}));
    assert!(off.text().contains("live activity off"), "{}", off.text());
    let off = cooee.send("DELETE", "/push/apns", &[], &json!({ "token": token }));
    assert_eq!(off.status, 200, "{}", off.text());
    let glance: Overview = cooee.typed("/glance");
    let island: Overview = cooee.post("/island", &json!({}));
    assert_eq!(island.at > 0, glance.at > 0);
    let gone = cooee.send("DELETE", "/island", &[], &json!({}));
    assert_eq!(gone.status, 200, "{}", gone.text());
    assert_eq!(cooee.stranger().get("/glance").status, 401);
}
