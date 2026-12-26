use std::{
    fs::File,
    net::{Ipv4Addr, SocketAddrV4},
    os::{fd::OwnedFd, unix::net::UnixStream as Pair},
    path::{Path, PathBuf},
};

use cooee_base::runner::command;

use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _, duplex},
    net::{TcpListener, UnixStream},
    task::JoinHandle,
};

use super::*;
use crate::guests::outlast;
use crate::scratch::owned;

const HOME: &[&str] = &[
    "0.0.0.0",
    "10.0.0.1",
    "10.255.255.255",
    "100.64.0.1",
    "100.100.100.100",
    "100.127.255.255",
    "127.0.0.1",
    "127.8.8.8",
    "169.254.169.254",
    "172.16.0.1",
    "172.31.255.255",
    "192.0.0.1",
    "192.168.1.1",
    "192.168.255.255",
    "198.18.0.1",
    "198.19.255.255",
    "224.0.0.251",
    "239.255.255.250",
    "255.255.255.255",
];
const WEB: &[&str] = &[
    "1.1.1.1",
    "8.8.8.8",
    "9.255.255.255",
    "11.0.0.0",
    "100.63.255.255",
    "100.128.0.0",
    "126.255.255.255",
    "128.0.0.0",
    "172.15.255.255",
    "172.32.0.0",
    "192.167.255.255",
    "192.169.0.0",
    "198.17.255.255",
    "198.20.0.0",
    "223.255.255.255",
];

fn at(ip: &str, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(ip.parse().unwrap(), port)
}

fn any(_: SocketAddrV4) -> bool {
    true
}

async fn ask(text: &str, may: fn(SocketAddrV4) -> bool) -> String {
    let (mut bot, filter) = duplex(4096);
    let served = tokio::spawn(answer(filter, may));
    bot.write_all(text.as_bytes()).await.unwrap();
    let mut out = String::new();
    bot.read_to_string(&mut out).await.unwrap();
    drop(bot);
    served.await.unwrap().unwrap();
    out
}

async fn site(reply: &'static str) -> (u16, JoinHandle<String>) {
    let site = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let port = site.local_addr().unwrap().port();
    let seen = tokio::spawn(async move {
        let (mut s, _) = site.accept().await.unwrap();
        let mut got = vec![0; 4096];
        let n = s.read(&mut got).await.unwrap();
        s.write_all(reply.as_bytes()).await.unwrap();
        String::from_utf8_lossy(&got[..n]).into_owned()
    });
    (port, seen)
}

#[test]
fn only_public_addresses_on_web_ports_are_reached() {
    for ip in HOME {
        assert!(!public(at(ip, 443)), "{ip} is not public");
    }
    for ip in WEB {
        assert!(public(at(ip, 443)) && public(at(ip, 80)), "{ip} is public");
        assert!(
            !public(at(ip, 22)) && !public(at(ip, 7780)),
            "{ip} on another port"
        );
    }
}

#[tokio::test]
async fn every_spelling_of_this_machine_is_refused() {
    for host in [
        "localhost",
        "127.0.0.1",
        "127.1",
        "2130706433",
        "0x7f000001",
        "0",
        "192.168.1.1",
    ] {
        for text in [
            format!("CONNECT {host}:443 HTTP/1.1\r\n\r\n"),
            format!("GET http://{host}/ HTTP/1.1\r\nhost: example.com\r\n\r\n"),
        ] {
            let out = ask(&text, public).await;
            assert!(out.starts_with("HTTP/1.1 403 "), "{text:?} got {out:?}");
        }
    }
}

#[tokio::test]
async fn what_is_not_a_web_request_is_refused() {
    for text in [
        "GET / HTTP/1.1\r\nhost: example.com\r\n\r\n",
        "GET https://example.com/ HTTP/1.1\r\n\r\n",
        "GET http://user@127.0.0.1/ HTTP/1.1\r\n\r\n",
        "CONNECT example.com HTTP/1.1\r\n\r\n",
        "CONNECT [::1]:443 HTTP/1.1\r\n\r\n",
        "CONNECT example.com:99999 HTTP/1.1\r\n\r\n",
        "CONNECT example.com:443\r\n\r\n",
        "hello\r\n\r\n",
    ] {
        let out = ask(text, any).await;
        assert!(out.starts_with("HTTP/1.1 400 "), "{text:?} got {out:?}");
    }
}

#[tokio::test]
async fn a_tunnel_passes_bytes_both_ways() {
    let (port, seen) = site("pong").await;
    let out = ask(
        &format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n\r\nping"),
        any,
    )
    .await;
    assert_eq!(out, "HTTP/1.1 200 OK\r\n\r\npong");
    assert_eq!(seen.await.unwrap(), "ping");
}

#[tokio::test]
async fn a_plain_page_is_asked_for_as_its_own_server_expects() {
    let (port, seen) = site("HTTP/1.1 200 OK\r\n\r\nhi").await;
    let text = format!(
        "GET http://127.0.0.1:{port}?q=1 HTTP/1.1\r\nHost: a\r\nProxy-Connection: keep-alive\r\nAccept: */*\r\n\r\n"
    );
    assert_eq!(ask(&text, any).await, "HTTP/1.1 200 OK\r\n\r\nhi");
    let asked = "GET /?q=1 HTTP/1.1\r\nHost: a\r\nAccept: */*\r\nconnection: close\r\n\r\n";
    assert_eq!(seen.await.unwrap(), asked);
}

#[tokio::test]
async fn a_broken_socket_ends_the_filter_with_the_reason() {
    let (broken, other) = Pair::pair().unwrap();
    drop(other);
    broken.set_nonblocking(true).unwrap();
    let listener = UnixListener::from_std(OwnedFd::from(broken).into()).unwrap();
    let ended = timeout(Duration::from_secs(2), serve(listener, &room())).await;
    assert!(ended.unwrap().is_err());
}

fn socket(name: &str) -> PathBuf {
    let name = format!("cooee-web-{name}-{}", std::process::id());
    owned(std::env::temp_dir().join(name))
}

fn start(at: &Path, room: &Arc<Semaphore>) -> JoinHandle<io::Result<()>> {
    std::fs::remove_file(at).ok();
    let (listener, room) = (UnixListener::bind(at).unwrap(), Arc::clone(room));
    tokio::spawn(async move { serve(listener, &room).await })
}

async fn refused(mut bot: UnixStream) {
    let mut out = String::new();
    let read = timeout(PATIENCE, bot.read_to_string(&mut out)).await;
    read.unwrap().unwrap();
    assert!(out.starts_with("HTTP/1.1 400 "), "{out:?}");
}

async fn nonsense(at: &Path) -> UnixStream {
    let mut bot = UnixStream::connect(at).await.unwrap();
    bot.write_all(b"hello\r\n\r\n").await.unwrap();
    bot
}

fn with_open_files(most: u16, test: &str) -> bool {
    if std::env::var_os("COOEE_FEW_FILES").is_some() {
        return true;
    }
    let script = format!("ulimit -n {most} && exec \"$0\" --exact web::tests::{test}");
    let ran = command("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg(std::env::current_exe().unwrap())
        .env("COOEE_FEW_FILES", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success() && out.contains("1 passed"), "{out}");
    false
}

#[tokio::test]
async fn connections_from_before_a_restart_still_count() {
    let (at, room) = (socket("restart"), Arc::new(Semaphore::new(2)));
    let first = start(&at, &room);
    let idle = UnixStream::connect(&at).await.unwrap();
    refused(nonsense(&at).await).await;
    first.abort();
    first.await.unwrap_err();
    let second = start(&at, &room);
    refused(nonsense(&at).await).await;
    second.abort();
    second.await.unwrap_err();
    let left = timeout(PATIENCE, room.acquire()).await.unwrap().unwrap();
    assert!(room.try_acquire().is_err(), "the idle one was forgotten");
    drop((idle, left));
    let all = timeout(PATIENCE, room.acquire_many(2)).await;
    assert!(all.unwrap().is_ok());
}

#[tokio::test]
async fn a_full_filter_leaves_open_files_for_the_rest_of_cooee() {
    if !with_open_files(256, "a_full_filter_leaves_open_files_for_the_rest_of_cooee") {
        return;
    }
    let (at, room) = (socket("full"), room());
    let served = start(&at, &room);
    let mut bots = Vec::new();
    for _ in 0..115 {
        bots.push(UnixStream::connect(&at).await.unwrap());
        tokio::task::yield_now().await;
    }
    let files: io::Result<Vec<File>> = (0..50).map(|_| File::open("/dev/null")).collect();
    assert!(files.is_ok(), "{files:?}");
    assert_eq!(room.available_permits(), 0);
    assert!(!served.is_finished());
}

#[tokio::test]
async fn running_out_of_open_files_does_not_end_the_filter() {
    if !with_open_files(64, "running_out_of_open_files_does_not_end_the_filter") {
        return;
    }
    let at = socket("out");
    let served = start(&at, &room());
    let mut files = Vec::new();
    while let Ok(file) = File::open("/dev/null") {
        files.push(file);
    }
    files.pop();
    let mut bot = nonsense(&at).await;
    let early = timeout(Duration::from_millis(50), bot.read_u8()).await;
    assert!(!matches!(early, Ok(Ok(_))), "it had no file to answer with");
    assert!(!served.is_finished());
    drop((files, bot));
    refused(nonsense(&at).await).await;
}

#[tokio::test]
async fn a_caller_that_hung_up_does_not_end_the_filter() {
    let gone = io::Error::from(io::ErrorKind::ConnectionAborted);
    outlast(gone).await.unwrap();
    let broken = io::Error::from(io::ErrorKind::InvalidInput);
    outlast(broken).await.unwrap_err();
}
