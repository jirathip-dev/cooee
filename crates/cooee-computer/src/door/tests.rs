use tokio::{
    io::{DuplexStream, duplex},
    process::Child,
};

use super::*;

const SOON: Duration = Duration::from_secs(5);
const HURRIED: &str = "
import runpy, socket, sys
real = socket.create_connection
socket.create_connection = lambda at, wait: real(at, wait / 50)
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name='__main__')
";
const SLOW_START: Duration = Duration::from_millis(400);

fn sh(script: &'static str) -> Open {
    Arc::new(move |ask: &Ask| {
        let mut sh = process::Command::new("/bin/sh");
        sh.args(["-c", script, "sh", &ask.server, &ask.chat, &ask.token]);
        sh
    })
}

fn opened(open: Open) -> DuplexStream {
    opened_in(&Room::of(1), open)
}

fn opened_in(room: &Room, open: Open) -> DuplexStream {
    let (bot, cooee) = duplex(4096);
    tokio::spawn(through(cooee, Arc::clone(&room.tools), open));
    bot
}

fn tools_end(port: &str) -> Child {
    let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/image/tools");
    Command::new("/usr/bin/python3")
        .args(["-I", "-c", HURRIED, tools, "cooee", port])
        .env("COOEE_MCP", "t1f ab12")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

async fn heard(bot: &mut DuplexStream) -> String {
    let mut said = String::new();
    timeout(SOON, bot.read_to_string(&mut said))
        .await
        .unwrap()
        .unwrap();
    said
}

#[tokio::test]
async fn a_bot_talks_to_the_program_its_first_line_names() {
    let mut bot = opened(sh("read line; echo \"$1 $2 $3 heard $line\""));
    bot.write_all(b"cooee t1f ab12\nhello\n").await.unwrap();
    assert_eq!(heard(&mut bot).await, "cooee t1f ab12 heard hello\n");
}

#[tokio::test]
async fn a_bot_that_hangs_up_still_gets_the_last_answer_and_the_program_ends() {
    let mut bot = opened(sh("cat >/dev/null; echo last"));
    bot.write_all(b"cooee t1f ab12\nhello\n").await.unwrap();
    bot.shutdown().await.unwrap();
    assert_eq!(heard(&mut bot).await, "last\n");
}

#[tokio::test]
async fn a_first_line_that_is_not_an_ask_opens_nothing() {
    let long = format!("cooee t1f {}\n", "a".repeat(2000));
    let wrong = [
        "\n",
        "cooee t1f\n",
        "cooee t1f ab12 more\n",
        "--config t1f ab12\n",
        "a/../b t1f ab12\n",
        "cooee  t1f\n",
        "cooee t1f ab\u{7f}\n",
        &long,
    ];
    for line in wrong {
        let mut bot = opened(sh("echo opened"));
        bot.write_all(line.as_bytes()).await.ok();
        bot.shutdown().await.ok();
        assert_eq!(heard(&mut bot).await, "", "{line:?}");
    }
}

#[tokio::test]
async fn a_bot_past_the_last_place_is_told_at_once_and_gets_in_when_one_is_free() {
    let room = Room::of(1);
    let ask = b"cooee t1f ab12\n";
    let mut first = opened_in(&room, sh("echo in; cat >/dev/null"));
    first.write_all(ask).await.unwrap();
    let mut word = [0; 3];
    first.read_exact(&mut word).await.unwrap();

    let mut second = opened_in(&room, sh("echo in"));
    second.write_all(ask).await.unwrap();
    let why = json!({ "refused": FULL }).to_string();
    assert_eq!(heard(&mut second).await.trim_end(), why);

    first.shutdown().await.unwrap();
    heard(&mut first).await;
    drop(timeout(SOON, room.tools.acquire()).await.unwrap().unwrap());
    let mut third = opened_in(&room, sh("echo in"));
    third.write_all(ask).await.unwrap();
    assert_eq!(heard(&mut third).await, "in\n");
}

#[tokio::test]
async fn a_bot_whose_tool_server_cannot_start_is_told() {
    let mut bot = opened(Arc::new(|_: &Ask| process::Command::new("/no/such/cooee")));
    bot.write_all(b"cooee t1f ab12\n").await.unwrap();
    assert!(heard(&mut bot).await.contains(UNOPENED));
}

#[tokio::test]
async fn the_computers_end_passes_on_why_it_was_refused() {
    let cooee = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = cooee.local_addr().unwrap().port().to_string();
    let none_left = Room::of(0);
    tokio::spawn(async move {
        while let Ok((from, _)) = cooee.accept().await {
            tokio::spawn(through(from, Arc::clone(&none_left.tools), sh("cat")));
        }
    });
    let mut bot = tools_end(&port);
    let mut ask = bot.stdin.take().unwrap();
    let mut told = BufReader::new(bot.stdout.take().unwrap()).lines();
    ask.write_all(b"{\"id\": 0, \"method\": \"initialize\"}\n")
        .await
        .unwrap();
    let told = timeout(SOON * 4, told.next_line()).await.unwrap().unwrap();
    let told = told.unwrap();
    assert!(told.contains("\"id\": 0") && told.contains(FULL), "{told}");
}

#[test]
fn an_ask_is_three_plain_words() {
    let ask = Ask::read("my-files_2 t19b ab12").unwrap();
    assert_eq!(ask.server, "my-files_2");
    assert_eq!((ask.chat.as_str(), ask.token.as_str()), ("t19b", "ab12"));
}

#[tokio::test]
async fn the_computers_end_joins_again_and_says_which_call_was_lost_when_cooee_restarts() {
    let cooee = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = cooee.local_addr().unwrap().port().to_string();
    let mut bot = tools_end(&port);
    let mut ask = bot.stdin.take().unwrap();
    let mut told = BufReader::new(bot.stdout.take().unwrap()).lines();
    let open = r#"{"id": 0, "method": "initialize"}"#;
    let call = |id: u8| format!("{{\"id\": {id}, \"method\": \"tools/call\"}}\n");
    let answer = |id: u8| format!("{{\"id\": {id}, \"result\": {{}}}}\n");

    ask.write_all(format!("{open}\n").as_bytes()).await.unwrap();
    let mut first = BufReader::new(cooee.accept().await.unwrap().0).lines();
    let next = first.next_line().await.unwrap();
    assert_eq!(next.as_deref(), Some("cooee t1f ab12"));
    assert_eq!(first.next_line().await.unwrap().as_deref(), Some(open));
    first
        .get_mut()
        .write_all(answer(0).as_bytes())
        .await
        .unwrap();
    assert!(told.next_line().await.unwrap().unwrap().contains("result"));
    ask.write_all(call(1).as_bytes()).await.unwrap();
    first.next_line().await.unwrap();
    drop(first);
    let lost = told.next_line().await.unwrap().unwrap();
    assert!(lost.contains("cooee restarted"), "{lost}");

    let mut again = BufReader::new(cooee.accept().await.unwrap().0).lines();
    again.next_line().await.unwrap();
    assert_eq!(again.next_line().await.unwrap().as_deref(), Some(open));
    ask.write_all(call(2).as_bytes()).await.unwrap();
    let dropped = timeout(SLOW_START, again.next_line()).await;
    assert!(dropped.is_err(), "it gave up on a server slow to start");
    again
        .get_mut()
        .write_all(answer(0).as_bytes())
        .await
        .unwrap();
    assert!(again.next_line().await.unwrap().unwrap().contains('2'));
    again
        .get_mut()
        .write_all(answer(2).as_bytes())
        .await
        .unwrap();
    let told = told.next_line().await.unwrap().unwrap();
    assert!(
        told.contains("\"id\": 2") && told.contains("result"),
        "{told}"
    );
}
