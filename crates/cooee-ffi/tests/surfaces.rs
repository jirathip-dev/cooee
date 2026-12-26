use crate::common::{self, Heard};

use std::sync::{Arc, Mutex};

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use cooee_ffi::StreamEvent;
use cooee_ffi::models::{ApnsEnvironment, GlanceItem, GlanceOption, GlanceOverview, GlancePending};
use cooee_proto::activity::{Glanced, Overview, Pending};
use cooee_proto::api::{ActivityToken, Alert, AlertAnswer, AlertAsk, ApnsToken, Here, Said};
use cooee_proto::shed_proto::ApprovalOption;

#[derive(Default)]
struct SurfaceLog {
    island_present: Vec<bool>,
    apns_added: Vec<ApnsToken>,
    apns_removed: Vec<ApnsToken>,
    activities: Vec<ActivityToken>,
    activities_removed: usize,
    tested: usize,
}

fn sample_overview(at: u64) -> Overview {
    Overview {
        at,
        asks: vec![Glanced {
            thread: "t-ask".into(),
            title: "Kestrel filings".into(),
            persona: "researcher".into(),
            name: "Researcher".into(),
            line: "Allow fetch on sec.gov?".into(),
            since: 1_700_000_000_000,
            request: Some(Pending {
                item: 42,
                tool: "fetch https://sec.gov/10-q".into(),
                options: vec![
                    ApprovalOption {
                        id: "deny".into(),
                        name: "Deny".into(),
                        kind: "reject_once".into(),
                    },
                    ApprovalOption {
                        id: "allow".into(),
                        name: "Allow".into(),
                        kind: "allow_once".into(),
                    },
                ],
            }),
            tools: None,
        }],
        blocked: vec![],
        running: vec![Glanced {
            thread: "t-run".into(),
            title: "Export for Kestrel".into(),
            persona: "analyst".into(),
            name: "Analyst".into(),
            line: "Parsing 10-Q tables...".into(),
            since: 1_700_000_120_000,
            request: None,
            tools: Some(6),
        }],
    }
}

async fn glance_handler() -> Json<Overview> {
    Json(sample_overview(1000))
}

async fn island_on(State(log): State<Arc<Mutex<SurfaceLog>>>) -> Json<Overview> {
    log.lock().unwrap().island_present.push(true);
    Json(sample_overview(2000))
}

async fn island_off(State(log): State<Arc<Mutex<SurfaceLog>>>) -> Json<Overview> {
    log.lock().unwrap().island_present.push(false);
    Json(Overview::default())
}

async fn add_apns(
    State(log): State<Arc<Mutex<SurfaceLog>>>,
    Json(tok): Json<ApnsToken>,
) -> Json<Said> {
    log.lock().unwrap().apns_added.push(tok);
    Json(Said::new("alerts on"))
}

async fn remove_apns(
    State(log): State<Arc<Mutex<SurfaceLog>>>,
    Json(tok): Json<ApnsToken>,
) -> Json<Said> {
    log.lock().unwrap().apns_removed.push(tok);
    Json(Said::new("alerts off"))
}

async fn add_activity(
    State(log): State<Arc<Mutex<SurfaceLog>>>,
    Json(tok): Json<ActivityToken>,
) -> Json<Said> {
    log.lock().unwrap().activities.push(tok);
    Json(Said::new("live activity on"))
}

async fn remove_activities(State(log): State<Arc<Mutex<SurfaceLog>>>) -> Json<Said> {
    log.lock().unwrap().activities_removed += 1;
    Json(Said::new("live activity off"))
}

async fn push_endpoints(State(log): State<Arc<Mutex<SurfaceLog>>>) -> Json<Vec<String>> {
    let list = log
        .lock()
        .unwrap()
        .apns_added
        .iter()
        .map(|t| format!("apns:{}", t.token))
        .collect();
    Json(list)
}

async fn push_test(State(log): State<Arc<Mutex<SurfaceLog>>>) -> (StatusCode, Json<Said>) {
    log.lock().unwrap().tested += 1;
    (StatusCode::OK, Json(Said::new("test alert sent")))
}

fn router(log: Arc<Mutex<SurfaceLog>>) -> Router {
    Router::new()
        .route("/api/v1/glance", get(glance_handler))
        .route("/api/v1/island", post(island_on).delete(island_off))
        .route("/api/v1/push/apns", post(add_apns).delete(remove_apns))
        .route(
            "/api/v1/push/activity",
            post(add_activity).delete(remove_activities),
        )
        .route("/api/v1/push/endpoints", get(push_endpoints))
        .route("/api/v1/push/test", post(push_test))
        .with_state(log)
}

#[tokio::test]
async fn glance_and_island_roundtrip() {
    let log = Arc::new(Mutex::new(SurfaceLog::default()));
    let url = common::serve(router(Arc::clone(&log))).await;
    let cli = common::client(&url, Some("tok"));

    let overview = cli.glance().await.unwrap();
    assert_eq!(overview.at, 1000);
    assert_eq!(
        overview.asks,
        vec![GlanceItem {
            thread: "t-ask".into(),
            title: "Kestrel filings".into(),
            persona: "researcher".into(),
            name: "Researcher".into(),
            line: "Allow fetch on sec.gov?".into(),
            since: 1_700_000_000_000,
            request: Some(GlancePending {
                item: 42,
                tool: "fetch https://sec.gov/10-q".into(),
                options: vec![
                    GlanceOption {
                        id: "deny".into(),
                        name: "Deny".into(),
                        kind: "reject_once".into(),
                    },
                    GlanceOption {
                        id: "allow".into(),
                        name: "Allow".into(),
                        kind: "allow_once".into(),
                    },
                ],
            }),
            tools: None,
        }]
    );
    assert_eq!(overview.running.len(), 1);
    assert_eq!(overview.running[0].tools, Some(6));

    assert_eq!(cli.island(true).await.unwrap().at, 2000);
    assert_eq!(cli.island(false).await.unwrap(), GlanceOverview::default());
    assert_eq!(log.lock().unwrap().island_present, vec![true, false]);
}

#[tokio::test]
async fn push_tokens_endpoints_and_test_roundtrip() {
    let log = Arc::new(Mutex::new(SurfaceLog::default()));
    let url = common::serve(router(Arc::clone(&log))).await;
    let cli = common::client(&url, Some("tok"));

    let added = cli
        .register_apns("deadbeef".into(), Some(ApnsEnvironment::Sandbox))
        .await
        .unwrap();
    assert_eq!(added, "alerts on");
    assert_eq!(cli.push_endpoints().await.unwrap(), vec!["apns:deadbeef"]);
    assert_eq!(cli.push_test().await.unwrap(), "test alert sent");
    let removed = cli
        .unregister_apns("deadbeef".into(), Some(ApnsEnvironment::Sandbox))
        .await
        .unwrap();
    assert_eq!(removed, "alerts off");
    let activity = cli
        .register_activity(
            "cafebabe".into(),
            Some("act-1".into()),
            Some(ApnsEnvironment::Production),
        )
        .await
        .unwrap();
    assert_eq!(activity, "live activity on");

    let guard = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(guard.apns_added.len(), 1);
    assert_eq!(guard.apns_removed.len(), 1);
    assert_eq!(guard.activities.len(), 1);
    assert_eq!(guard.activities[0].activity.as_deref(), Some("act-1"));
    assert_eq!(guard.tested, 1);
    let off = cli.unregister_activity().await.unwrap();
    assert_eq!(off, "live activity off");
    assert_eq!(log.lock().unwrap().activities_removed, 1);
}

type Asked = Arc<Mutex<Vec<Option<String>>>>;

async fn alerts(State(asked): State<Asked>, headers: axum::http::HeaderMap) -> impl IntoResponse {
    let since = headers.get("last-event-id");
    let since = since.map(|v| v.to_str().unwrap().to_owned());
    let n = {
        let mut asked = asked.lock().unwrap();
        asked.push(since);
        asked.len()
    };
    let body = match n {
        1 => concat!(
            "id: 4\nevent: changed\ndata: {}\n\n",
            "id: 5\nevent: alert\ndata: {\"tag\":\"t1\",\"thread\":\"t1\",\"title\":\"Chief needs you\",",
            "\"body\":\"Use your Mini?\",\"waits\":true,\"ask\":{\"thread\":\"t1\",\"item\":7,",
            "\"allow\":{\"option\":\"allow\",\"face_id\":true},\"deny\":{\"option\":\"deny\"}}}\n\n"
        ),
        2 => {
            "id: 6\nevent: alert\ndata: {\"tag\":\"t2\",\"title\":\"Writer\",\"body\":\"Done.\"}\n\nid: 7\nevent: alert-over\ndata: {\"tag\":\"t1\"}\n\n"
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([("content-type", "text/event-stream")], body).into_response()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_macs_alerts_go_on_after_the_last_one_until_the_server_has_none() {
    let asked = Asked::default();
    let app = Router::new()
        .route("/api/v1/notifications/events", get(alerts))
        .with_state(Arc::clone(&asked));
    let cli = common::client(&common::serve(app).await, Some("tok"));
    let (ear, rx) = common::Ear::new();
    let _alerts = cli.alerts(ear).unwrap();
    let heard = tokio::task::spawn_blocking(move || common::until_end(&rx));
    let heard = heard.await.unwrap();
    let got: Vec<&Alert> = heard
        .iter()
        .filter_map(|h| match h {
            Heard::Event(StreamEvent::Alert { alert }) => Some(alert),
            _ => None,
        })
        .collect();
    let ask = AlertAsk {
        thread: "t1".into(),
        item: 7,
        allow: AlertAnswer {
            option: "allow".into(),
            face_id: true,
        },
        deny: AlertAnswer {
            option: "deny".into(),
            face_id: false,
        },
    };
    assert_eq!((got[0].waits, got[0].ask.as_ref()), (true, Some(&ask)));
    assert_eq!((got[1].body.as_str(), &got[1].ask), ("Done.", &None));
    assert_eq!(got.len(), 2);
    let over = |h: &Heard| matches!(h, Heard::Event(StreamEvent::AlertOver { tag }) if tag == "t1");
    assert!(heard.iter().any(over));
    assert!(matches!(
        heard.last(),
        Some(Heard::End(Some(cooee_ffi::FfiError::Http {
            status: 404,
            ..
        })))
    ));
    let since = [None, Some("5".to_owned()), Some("7".to_owned())];
    assert_eq!(*asked.lock().unwrap(), since);
}

#[tokio::test]
async fn a_mac_says_when_its_owner_is_there_and_when_they_left() {
    let app = Router::new().route(
        "/api/v1/notifications/here",
        post(async |Json(here): Json<Here>| Json(Said::new(format!("{here:?}"))))
            .delete(async || Json(Said::new("away"))),
    );
    let cli = common::client(&common::serve(app).await, Some("tok"));
    let here = Here {
        alerts: true,
        chat: Some("t1".into()),
        idle: 1500,
    };
    let said = cli.mac_here(Some(here.clone())).await.unwrap();
    assert_eq!(said, format!("{here:?}"));
    assert_eq!(cli.mac_here(None).await.unwrap(), "away");
}
