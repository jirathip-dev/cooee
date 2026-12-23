use super::*;
use crate::http::header;

async fn squeezed(accepts: bool, body: Body) -> Response {
    let text = ([("content-type", "text/plain")], body).into_response();
    compress(accepts, text).await
}

fn asking(method: Method, encoding: &str) -> Request {
    Request::builder()
        .method(method)
        .header("accept-encoding", encoding)
        .body(Body::empty())
        .unwrap()
}

#[tokio::test]
async fn a_squeezable_answer_always_varies_and_one_too_big_or_unsized_is_sent_as_it_comes() {
    let small = squeezed(false, Body::from("hi")).await;
    assert_eq!(header(small.headers(), "vary"), Some("accept-encoding"));
    let big = vec![b'a'; 4096];
    let zipped = squeezed(true, Body::from(big.clone())).await;
    assert_eq!(header(zipped.headers(), "content-encoding"), Some("gzip"));
    assert_eq!(zipped.headers().get_all("vary").iter().count(), 1);
    let huge = squeezed(true, Body::from(vec![b'a'; HELD + 1])).await;
    assert_eq!(header(huge.headers(), "content-encoding"), None);
    let chunks = futures_util::stream::iter([Ok::<_, std::io::Error>(big)]);
    let streamed = squeezed(true, Body::from_stream(chunks)).await;
    assert_eq!(header(streamed.headers(), "content-encoding"), None);
    assert_eq!(header(streamed.headers(), "vary"), Some("accept-encoding"));
}

#[tokio::test]
async fn a_handler_that_already_varies_by_encoding_gets_no_second_vary() {
    for already in ["Accept-Encoding", "origin, accept-encoding", "*"] {
        let text = [("content-type", "text/plain"), ("vary", already)];
        let answer = compress(true, (text, Body::from("hi")).into_response()).await;
        let vary: Vec<_> = answer.headers().get_all("vary").iter().collect();
        assert_eq!(vary, [already], "{already}");
    }
    let text = [("content-type", "text/plain"), ("vary", "origin")];
    let answer = compress(true, (text, Body::from("hi")).into_response()).await;
    assert_eq!(answer.headers().get_all("vary").iter().count(), 2);
}

#[tokio::test]
async fn a_partial_or_bodiless_answer_keeps_its_bytes_and_its_range() {
    let big = vec![b'a'; 4096];
    let range = [
        ("content-type", "text/plain"),
        ("content-range", "bytes 0-4095/9000"),
    ];
    let partial = (StatusCode::PARTIAL_CONTENT, range, Body::from(big.clone())).into_response();
    let ranged = (range, Body::from(big.clone())).into_response();
    let unchanged = (StatusCode::NOT_MODIFIED, [range[0]], Body::empty()).into_response();
    for answer in [partial, ranged, unchanged] {
        let status = answer.status();
        let answer = compress(true, answer).await;
        assert_eq!(
            header(answer.headers(), "content-encoding"),
            None,
            "{status}"
        );
        assert_eq!(header(answer.headers(), "vary"), None, "{status}");
    }
    let partial = (StatusCode::PARTIAL_CONTENT, range, Body::from(big.clone())).into_response();
    let answer = compress(true, partial).await;
    let range = header(answer.headers(), "content-range");
    assert_eq!(range, Some("bytes 0-4095/9000"));
    assert_eq!(to_bytes(answer.into_body(), HELD).await.unwrap(), big);
}

#[test]
fn gzip_is_accepted_by_name_in_any_case_or_by_a_star_and_refused_at_q_zero() {
    for yes in [
        "gzip",
        "GZip",
        "br, gzip;q=0.5",
        "*",
        "br, *;q=0.1",
        "gzip;Q=1",
    ] {
        assert!(accepts(&asking(Method::GET, yes)), "{yes}");
    }
    for no in [
        "br",
        "gzip;q=0",
        "GZIP; q=0.0",
        "*;q=0",
        "gzip;q=0, *",
        "gzip;q=bad, *",
        "gzip;q=2, *",
        "gzip;q=, *",
        "identity",
        "",
    ] {
        assert!(!accepts(&asking(Method::GET, no)), "{no}");
    }
}

#[test]
fn a_head_call_is_never_squeezed() {
    assert!(!accepts(&asking(Method::HEAD, "gzip")));
    assert!(accepts(&asking(Method::POST, "gzip")));
}

#[test]
fn every_accept_encoding_line_is_read() {
    let mut req = asking(Method::GET, "br");
    req.headers_mut()
        .append("accept-encoding", HeaderValue::from_static("gzip"));
    assert!(accepts(&req));
    req.headers_mut()
        .append("accept-encoding", HeaderValue::from_static("gzip;q=0"));
    assert!(
        accepts(&req),
        "the first gzip entry decides, as in one line"
    );
    let mut req = asking(Method::GET, "gzip;q=0");
    req.headers_mut()
        .append("accept-encoding", HeaderValue::from_static("*"));
    assert!(!accepts(&req));
}
