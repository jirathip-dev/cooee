use super::*;
use reqwest::header::HeaderValue;

#[test]
fn the_token_is_the_cooee_cookie_not_the_claim() {
    let mut h = HeaderMap::new();
    h.append(
        SET_COOKIE,
        HeaderValue::from_static("cooee_claim=c; Path=/"),
    );
    assert_eq!(cookie(&h, COOKIE), None);
    h.append(
        SET_COOKIE,
        HeaderValue::from_static("cooee=tok; Path=/; HttpOnly"),
    );
    assert_eq!(cookie(&h, COOKIE).as_deref(), Some("tok"));
}

#[test]
fn a_server_url_must_be_http_with_a_host() {
    let server = |url: &str| Server {
        url: url.into(),
        token: None,
    };
    assert!(Conn::new(&server("ftp://mac"), "Mac".into(), 0).is_err());
    assert!(Conn::new(&server("not a url"), "Mac".into(), 0).is_err());
    for extra in [
        "http://mac/?a=1",
        "http://mac/#x",
        "http://me@mac",
        "http://me:pw@mac",
    ] {
        assert!(
            Conn::new(&server(extra), "Mac".into(), 0).is_err(),
            "{extra}"
        );
    }
    let conn = Conn::new(&server("https://mac.example:4747/"), "Mac".into(), 0).unwrap();
    assert_eq!(conn.server().url, "https://mac.example:4747");
}

#[test]
fn a_zero_retry_waits_the_floor() {
    let server = Server {
        url: "http://mac".into(),
        token: None,
    };
    assert_eq!(
        Conn::new(&server, "Mac".into(), 0).unwrap().retry,
        MIN_RETRY
    );
    assert_eq!(
        Conn::new(&server, "Mac".into(), 2000).unwrap().retry,
        Duration::from_secs(2)
    );
}

#[test]
fn only_a_2xx_is_a_success_and_a_3xx_is_no_typed_answer() {
    let reply = |status| Reply {
        status,
        headers: HeaderMap::new(),
        body: Vec::new(),
    };
    assert!(reply(204).ok().is_ok());
    assert!(reply(302).ok().is_err() && reply(404).ok().is_err());
    assert!(reply(403).typed().is_ok() && reply(200).typed().is_ok());
    assert!(reply(302).typed().is_err() && reply(500).typed().is_err());
    assert!(reply(410).typed().is_ok() && reply(429).typed().is_ok());
    assert!(reply(404).typed().is_err() && reply(401).typed().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_accepts_then_falls_silent_times_out() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let silent = tokio::spawn(async move {
        let (_socket, _) = listener.accept().await.unwrap();
        std::future::pending::<()>().await;
    });
    let server = Server { url, token: None };
    let mut conn = Conn::new(&server, "Mac".into(), 0).unwrap();
    conn.timeout = Duration::from_millis(200);
    let asked = tokio::time::timeout(Duration::from_secs(10), conn.get("/health")).await;
    assert!(matches!(asked, Ok(Err(FfiError::Network { .. }))));
    silent.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_past_the_cap_is_refused_with_or_without_a_length_and_a_refusal_keeps_its_status()
{
    use axum::body::{Body, Bytes};
    use futures_util::stream;
    let app = axum::Router::new()
        .route(
            "/api/v1/sized",
            axum::routing::get(|| async { vec![b'x'; 4096] }),
        )
        .route(
            "/api/v1/chunked",
            axum::routing::get(|| async {
                let chunks =
                    (0..8).map(|_| Ok::<_, std::convert::Infallible>(Bytes::from(vec![b'x'; 512])));
                Body::from_stream(stream::iter(chunks))
            }),
        )
        .route(
            "/api/v1/long-message",
            axum::routing::get(|| async { vec![b'x'; 3 << 20] }),
        )
        .route(
            "/api/v1/fits",
            axum::routing::get(|| async { vec![b'x'; 1024] }),
        )
        .route(
            "/api/v1/refused",
            axum::routing::get(|| async {
                (
                    axum::http::StatusCode::FORBIDDEN,
                    [("cooee-error", "1")],
                    vec![b'x'; 4096],
                )
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await });
    let mut conn = Conn::new(&Server { url, token: None }, "Mac".into(), 0).unwrap();
    assert_eq!(conn.get("/long-message").await.unwrap().body.len(), 3 << 20);
    conn.max_body = 1024;
    for path in ["/sized", "/chunked"] {
        assert!(
            matches!(conn.get(path).await, Err(FfiError::Decode { .. })),
            "{path}"
        );
    }
    assert_eq!(conn.get("/fits").await.unwrap().body.len(), 1024);
    let refused = conn.get("/refused").await.err();
    let want = FfiError::Http {
        status: 403,
        text: String::new(),
    };
    assert_eq!(refused, Some(want));
}
