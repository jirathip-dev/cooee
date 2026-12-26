#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use cooee_ffi::models::{skill_draft, skill_title};
use cooee_proto::api::{Empty, FetchedSkill, SkillDraft, SkillLink, codec};

use crate::common::{client, refused, serve};

const COMMIT: &str = "1111111111111111111111111111111111111111";

fn answer<T: serde::Serialize>(body: &T) -> Response {
    let body = codec::encode(body).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

fn no(why: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, [("cooee-error", "1")], why).into_response()
}

fn notes(body: &str) -> SkillDraft {
    SkillDraft {
        name: "trip-notes".into(),
        description: "Turns plans into a page".into(),
        body: body.into(),
    }
}

async fn read(Path(name): Path<String>) -> Response {
    if name == "gone" {
        return no("There is no skill “Gone” any more.");
    }
    answer(&notes("1. Pack"))
}

async fn save(Path(_): Path<String>, body: Bytes) -> Response {
    let draft: SkillDraft = codec::decode(&body).unwrap();
    if draft.name == "bills" {
        return no("There is a skill “Bills” already.");
    }
    answer(&draft)
}

async fn remove(Path(name): Path<String>) -> Response {
    if name == "gone" {
        return no("There is no skill “Gone” any more.");
    }
    answer(&Empty {})
}

async fn link(body: Bytes) -> Response {
    let ask: SkillLink = codec::decode(&body).unwrap();
    if ask.commit.as_deref().is_some_and(|c| c != COMMIT) {
        return no("That skill changed.");
    }
    let text = if ask.commit.is_some() {
        "saved"
    } else {
        "shown"
    };
    answer(&FetchedSkill {
        skill: notes(text),
        commit: COMMIT.into(),
        source: "https://github.com/acme/kit/blob/1/trip-notes/SKILL.md".into(),
        ..FetchedSkill::default()
    })
}

async fn fake() -> String {
    let one = get(read).put(save).delete(remove);
    let app = Router::new()
        .route("/api/v1/personas/ada/skills/{name}", one)
        .route("/api/v1/personas/ada/skill-link", post(link));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn a_skill_is_read_saved_and_removed_and_a_refusal_says_why() {
    let c = client(&fake().await, Some("tok"));
    let (ada, name) = (|| "ada".to_owned(), || "trip-notes".to_owned());
    let had = c.skill(ada(), name()).await.unwrap();
    assert_eq!(had, notes("1. Pack"));
    let renamed = skill_draft(
        &had.name,
        "Trip plans",
        &had.description,
        "1. Pack\n2. Go\n",
    );
    assert_eq!(
        (renamed.name.as_str(), renamed.body.as_str()),
        ("trip-plans", "1. Pack\n2. Go")
    );
    let saved = c.save_skill(ada(), name(), renamed.clone()).await.unwrap();
    assert_eq!(
        (skill_title(&saved.name).as_str(), &saved),
        ("Trip plans", &renamed)
    );
    let taken = skill_draft("", "Bills", "x", "y");
    let why = c.save_skill(ada(), name(), taken).await.unwrap_err();
    assert_eq!(why, refused(400, "There is a skill “Bills” already."));
    c.delete_skill(ada(), name()).await.unwrap();
    let gone = refused(400, "There is no skill “Gone” any more.");
    assert_eq!(c.skill(ada(), "gone".into()).await.unwrap_err(), gone);
    assert_eq!(
        c.delete_skill(ada(), "gone".into()).await.unwrap_err(),
        gone
    );
    assert!(c.skill(ada(), "../rules".into()).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_linked_skill_is_shown_first_then_saved_at_the_commit_it_was_shown_at() {
    let c = client(&fake().await, Some("tok"));
    let from = "https://github.com/acme/kit/tree/main/trip-notes";
    let shown = c.read_skill_link("ada".into(), from.into()).await.unwrap();
    assert_eq!(
        (
            shown.link.as_str(),
            shown.commit.as_str(),
            shown.skill.body.as_str()
        ),
        (from, COMMIT, "shown")
    );
    let saved = c
        .add_linked_skill("ada".into(), shown.clone())
        .await
        .unwrap();
    assert_eq!(saved.skill.body, "saved");
    let mut other = shown;
    other.commit = "2".repeat(40);
    let why = c.add_linked_skill("ada".into(), other).await.unwrap_err();
    assert_eq!(why, refused(400, "That skill changed."));
}
