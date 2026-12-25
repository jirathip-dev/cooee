use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use cooee_ffi::models::{RoutineItem, routine_faults, routine_refusal};
use cooee_proto::api::{
    Happening, PastRun, Repeat, RoutineDraft, RoutineField, RoutineKey, RoutineRow, RoutineSave,
    RoutineSheet, codec,
};
use serde::Serialize;

use crate::common::{client, serve};

type Saved = Arc<Mutex<Vec<RoutineSave>>>;

fn plan() -> RoutineDraft {
    RoutineDraft {
        name: "Morning plan".into(),
        prompt: "Read my calendar.".into(),
        time: "7:30".into(),
        ..RoutineDraft::blank("ada".into(), "2026-12-26".into())
    }
}

fn sheet(id: &str, draft: RoutineDraft, on: bool) -> RoutineSheet {
    RoutineSheet {
        id: id.into(),
        draft,
        on,
        next: "next run tomorrow at 7:30".into(),
        runs: vec![PastRun {
            when: "Yesterday 7:30".into(),
            said: "Failed: calendar signed out".into(),
            failed: true,
        }],
        url: None,
        offers: vec![Happening::Webhook],
    }
}

fn answer<T: Serialize>(a: &T) -> Response {
    let body = codec::encode(a).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

async fn put(State(saved): State<Saved>, body: Bytes) -> Response {
    let save: RoutineSave = codec::decode(&body).unwrap();
    saved.lock().unwrap().push(save.clone());
    if save.draft.repeat == Repeat::Once {
        let why = "BAD_DATE: Pick a time later than now.";
        return (StatusCode::BAD_REQUEST, [("cooee-error", "1")], why).into_response();
    }
    answer(&sheet("r-1", save.draft, save.on))
}

async fn make(body: Bytes) -> Response {
    answer(&sheet("r-2", codec::decode(&body).unwrap(), true))
}

async fn fake() -> (String, Saved) {
    let saved = Saved::default();
    let app = Router::new()
        .route(
            "/api/v1/threads/t-1/routine",
            get(|| async { answer(&sheet("", plan(), true)) }).post(make),
        )
        .route(
            "/api/v1/routines/r-1",
            get(|| async { answer(&sheet("r-1", plan(), true)) }).put(put),
        )
        .route(
            "/api/v1/routines/r-1/key",
            get(|| async {
                answer(&RoutineKey {
                    key: "s3cret".into(),
                })
            }),
        )
        .with_state(Arc::clone(&saved));
    (serve(app).await, saved)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_routines_sheet_is_read_made_and_saved_whole() {
    let (url, saved) = fake().await;
    let c = client(&url, Some("tok"));
    assert_eq!(
        c.new_routine("t-1".into()).await.unwrap(),
        sheet("", plan(), true)
    );
    let made = c.create_routine("t-1".into(), plan()).await.unwrap();
    assert_eq!(made, sheet("r-2", plan(), true));
    let read = c.routine("r-1".into()).await.unwrap();
    assert!(read.runs[0].failed);
    let off = c.save_routine("r-1".into(), plan(), false).await.unwrap();
    assert!(!off.on);
    let want = RoutineSave {
        draft: plan(),
        on: false,
    };
    assert_eq!(*saved.lock().unwrap(), [want]);
    assert_eq!(c.routine_key("r-1".into()).await.unwrap(), "s3cret");
    assert!(c.routine("../personas".into()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_save_names_its_field() {
    let (url, _) = fake().await;
    let once = RoutineDraft {
        repeat: Repeat::Once,
        ..plan()
    };
    let c = client(&url, Some("tok"));
    let refused = c.save_routine("r-1".into(), once, true).await.unwrap_err();
    let fault = routine_refusal(&refused.to_string());
    assert_eq!(fault.field, Some(RoutineField::Date));
    assert_eq!(fault.why, "Pick a time later than now.");
    let bad = RoutineDraft {
        time: "7.30".into(),
        prompt: String::new(),
        ..plan()
    };
    let fields: Vec<_> = routine_faults(&bad).iter().map(|f| f.field).collect();
    assert_eq!(
        fields,
        [Some(RoutineField::Time), Some(RoutineField::Prompt)]
    );
}

#[test]
fn a_heartbeats_row_opens_no_sheet() {
    let row = |id: &str| {
        RoutineItem::from(RoutineRow {
            id: id.into(),
            name: "x".into(),
            when: "Every day at 7:30".into(),
            on: true,
            url: None,
            next: None,
        })
    };
    assert!(row("r-1").opens);
    assert!(!row("heartbeat").opens);
}
