#![allow(clippy::unwrap_used, reason = "test helpers fail the test loudly")]

use axum::Router;
use axum::body::Bytes;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use cooee_ffi::models::{ConnectorPick, ConnectorSignInInfo};
use cooee_proto::agents::Agent;
use cooee_proto::api::{
    AccountRef, ConnectorAdd, ConnectorAdded, ConnectorSignIn, FlowState, OwnerClient, Said,
    SignInStart, TokenPaste, codec,
};
use cooee_proto::mcp::Pick;
use serde::Serialize;

use crate::common::{client, refused, serve};

fn typed(value: &impl Serialize) -> Response {
    let body = codec::encode(value).unwrap();
    ([(header::CONTENT_TYPE, codec::CONTENT_TYPE)], body).into_response()
}

fn no(why: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, [("cooee-error", "1")], why).into_response()
}

fn said() -> Response {
    typed(&Said::new("done".to_owned()))
}

async fn add(body: Bytes) -> Response {
    let asked: ConnectorAdd = codec::decode(&body).unwrap();
    let name = match (asked.catalogue.as_str(), asked.url.as_deref()) {
        ("linear", None) => "linear",
        ("", Some("https://mcp.example.com/mcp")) => "mcp-example-com",
        _ => return no("isn't an https URL"),
    };
    typed(&ConnectorAdded {
        name: name.to_owned(),
        reviewed: false,
    })
}

async fn sign_in(body: Bytes) -> Response {
    let ConnectorSignIn { account, origin } = codec::decode(&body).unwrap();
    typed(&SignInStart {
        flow: account,
        open: Some(origin),
        ..SignInStart::default()
    })
}

async fn token(body: Bytes) -> Response {
    let TokenPaste { flow, value } = codec::decode(&body).unwrap();
    if (flow.as_str(), value.as_str()) == ("f1", "tok-1") {
        return said();
    }
    no("a token is one line")
}

async fn own_client(body: Bytes) -> Response {
    let OwnerClient { id, secret } = codec::decode(&body).unwrap();
    if (id.as_str(), secret.as_deref()) == ("app", Some("s3cret")) {
        return said();
    }
    no("a client id is one line")
}

async fn sign_out(body: Bytes) -> Response {
    let AccountRef { account } = codec::decode(&body).unwrap();
    if account == "work" {
        said()
    } else {
        no("no such account")
    }
}

async fn pick(body: Bytes) -> Response {
    let mcp: Vec<Pick> = codec::decode(&body).unwrap();
    typed(&Agent {
        id: "chief".to_owned(),
        mcp,
        ..Agent::default()
    })
}

async fn fake() -> String {
    let flow = FlowState {
        state: "failed".to_owned(),
        connector: "linear".to_owned(),
        account: "work".to_owned(),
        why: Some("the service said: access_denied".to_owned()),
    };
    let app = Router::new()
        .route("/api/v1/connectors", post(add))
        .route(
            "/api/v1/connectors/linear",
            axum::routing::delete(|| async { said() }),
        )
        .route("/api/v1/connectors/linear/signin", post(sign_in))
        .route("/api/v1/connectors/linear/token", post(token))
        .route("/api/v1/connectors/linear/client", post(own_client))
        .route("/api/v1/connectors/linear/signout", post(sign_out))
        .route(
            "/api/v1/connectors/flows/f1",
            get(|| async move { typed(&flow) }),
        )
        .route("/api/v1/personas/chief/connectors", put(pick));
    serve(app).await
}

#[tokio::test(flavor = "multi_thread")]
async fn one_is_added_by_name_or_address_and_removed() {
    let c = client(&fake().await, Some("tok"));
    assert_eq!(
        c.add_connector("linear".into()).await.as_deref(),
        Ok("linear")
    );
    let by = |url: &str| c.add_connector_url(url.into(), None);
    let added = by("https://mcp.example.com/mcp").await;
    assert_eq!(added.as_deref(), Ok("mcp-example-com"));
    let bad = by("http://mcp.example.com").await;
    assert_eq!(bad, Err(refused(400, "isn't an https URL")));
    assert_eq!(c.remove_connector("linear".into()).await, Ok(()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sign_in_goes_from_the_servers_own_address_and_says_how_it_ended() {
    let url = fake().await;
    let c = client(&format!("{url}/"), Some("tok"));
    let start = c
        .connector_signin("linear".into(), " My Work ".into())
        .await
        .unwrap();
    assert_eq!(start.flow, "my-work", "a typed name fits the server");
    assert_eq!(
        start.open.as_deref(),
        Some(url.as_str()),
        "no path, no slash"
    );
    assert_eq!(c.connector_callback(), format!("{url}/connectors/callback"));
    let flow = c.connector_flow("f1".into()).await.unwrap();
    assert_eq!(flow.state, "failed");
    assert_eq!(flow.why.as_deref(), Some("the service said: access_denied"));
    let out = |account: &str| c.connector_signout("linear".into(), account.into());
    assert_eq!(out("work").await, Ok(()));
    assert_eq!(out("home").await, Err(refused(400, "no such account")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_or_client_secret_goes_to_the_server_and_is_never_in_debug_text() {
    let c = client(&fake().await, Some("tok"));
    let paste = |value: &str| c.connector_token("linear".into(), "f1".into(), value.into());
    assert_eq!(paste("tok-1").await, Ok(()));
    let refusal = paste("tok-2").await;
    assert_eq!(refusal, Err(refused(400, "a token is one line")));
    assert!(!format!("{refusal:?}").contains("tok-2"));
    let own = c.connector_client("linear".into(), "app".into(), Some("s3cret".into()));
    assert_eq!(own.await, Ok(()));
    let shown = ConnectorSignInInfo {
        flow: "f1".into(),
        help: None,
        open: Some("https://auth.example/?state=s3cret".into()),
        until: None,
    };
    assert!(!format!("{shown:?}").contains("s3cret"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bots_picks_carry_the_account_and_the_tools() {
    let c = client(&fake().await, Some("tok"));
    let picks = vec![ConnectorPick {
        server: "linear".into(),
        account: Some("work".into()),
        tools: Some(vec!["list_issues".into()]),
    }];
    let saved = c
        .set_persona_connectors("chief".into(), picks.clone())
        .await;
    assert_eq!(saved.unwrap().mcp, picks);
}
