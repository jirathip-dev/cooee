use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};

use super::*;

fn serve(answer: &'static str) -> (String, thread::JoinHandle<Vec<u8>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/mcp", l.local_addr().unwrap());
    let seen = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut got = vec![0; 8192];
        let n = s.read(&mut got).unwrap();
        s.write_all(answer.as_bytes()).unwrap();
        got.truncate(n);
        got
    });
    (url, seen)
}

#[test]
fn a_redirect_is_answered_not_followed() {
    let (url, seen) = serve(
        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/elsewhere\r\nContent-Length: 0\r\n\r\n",
    );
    let s = stream("GET", &url, &["Authorization: Bearer k".to_owned()], None).unwrap();
    assert_eq!(
        (s.status, s.header("location")),
        (302, Some("http://127.0.0.1:9/elsewhere"))
    );
    let got = String::from_utf8(seen.join().unwrap()).unwrap();
    assert!(got.contains("Authorization: Bearer k"), "{got}");
    let (url, _) = serve(
        "HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:9/x\r\nContent-Length: 0\r\n\r\n",
    );
    assert_eq!(fetch("POST", &url, &[], Some(b"{}")).unwrap().status, 307);
}

#[test]
fn brackets_and_braces_in_a_url_are_sent_as_they_are() {
    let (url, seen) = serve("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok");
    let url = format!("{url}?filter[status]=open&q={{a}}");
    assert_eq!(fetch("GET", &url, &[], None).unwrap().status, 200);
    let got = String::from_utf8(seen.join().unwrap()).unwrap();
    assert!(
        got.starts_with("GET /mcp?filter[status]=open&q={a} "),
        "{got}"
    );
}

#[test]
fn plain_http_goes_only_to_this_mac() {
    for local in [
        "http://127.0.0.1:9/x",
        "http://localhost/x",
        "HTTP://[::1]:80",
        "http://u@127.0.0.2",
    ] {
        assert_eq!(protocols(local), "=https,http", "{local}");
    }
    for far in [
        "https://api.example",
        "http://api.example/x",
        "http://127.0.0.1.example",
        "http://localhost@evil.example/",
    ] {
        assert_eq!(protocols(far), "=https", "{far}");
    }
    let err = fetch(
        "GET",
        "http://example.invalid/x",
        &["Authorization: Bearer k".to_owned()],
        None,
    );
    assert!(
        err.unwrap_err().contains("http"),
        "refused before any lookup"
    );
}

#[test]
fn a_binary_body_arrives_whole() {
    let (url, seen) = serve("HTTP/1.1 201 Created\r\nContent-Length: 2\r\n\r\nok");
    let body = [0_u8, 159, 146, 150, b'"', b'\n'];
    let r = fetch("POST", &url, &[], Some(&body)).unwrap();
    assert_eq!((r.status, r.body.as_str()), (201, "ok"));
    assert!(seen.join().unwrap().ends_with(&body));
}

#[test]
fn a_stopped_stream_ends_its_lines_and_its_connection_while_the_server_keeps_it_open() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sse", l.local_addr().unwrap());
    let server = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut got = [0; 8192];
        assert!(s.read(&mut got).unwrap() > 0);
        s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\r\nfirst\n")
            .unwrap();
        s.read(&mut got).map_err(|e| e.kind())
    });
    let Stream {
        mut lines, stop, ..
    } = stream("GET", &url, &[], None).unwrap();
    assert_eq!(lines.next().as_deref(), Some("first"));
    let reader = thread::spawn(move || lines.next());
    stop();
    assert_eq!(reader.join().unwrap(), None);
    assert_eq!(server.join().unwrap(), Ok(0), "curl hung up");
    stop();
}
