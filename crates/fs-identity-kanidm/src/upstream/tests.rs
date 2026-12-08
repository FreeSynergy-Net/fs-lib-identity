//! The adapter over upstream's client, against an in-process answerer on 127.0.0.1 (plain HTTP,
//! only reachable from here: the public constructor refuses it).
//!
//! Pattern: Test Double — the answerer records what upstream's client really sends.

use std::sync::{Arc, Mutex};

use kanidm_client::{KanidmClient, KanidmClientBuilder};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::UpstreamGroups;
use crate::api::{AccountApi, GroupApi};
use crate::error::Error;
use crate::token::Token;

const SECRET: &str = "super-secret-value";
/// Upstream's debug builds end the process if the server's version differs from the client's.
const VERSION: &str = "1.12.2";

type Log = Arc<Mutex<Vec<String>>>;

/// The `x-kanidm-version` the answerer puts on the reply to a request line; `None`: no such header.
type Versions = fn(&str) -> Option<&'static str>;

/// Answers every request with `status` and `body`; records "METHOD path | authorization | body".
async fn server(status: u16, body: &'static str) -> (UpstreamGroups, Log) {
    let (client, base, log) = listen(status, body, |_| Some(VERSION)).await;
    client.set_token(SECRET.into()).await;
    (UpstreamGroups::over(client, base), log)
}

/// The answerer and an upstream client for it, without a token yet.
async fn listen(
    status: u16,
    body: &'static str,
    versions: Versions,
) -> (KanidmClient, String, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let log = Log::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(answer(stream, status, body, versions, seen.clone()));
        }
    });
    let client = KanidmClientBuilder::new()
        .address(base.clone())
        .no_proxy()
        .build()
        .unwrap();
    (client, base, log)
}

async fn answer(mut stream: TcpStream, status: u16, body: &str, versions: Versions, log: Log) {
    let mut read = Vec::new();
    loop {
        let mut chunk = [0u8; 1024];
        let n = stream.read(&mut chunk).await.unwrap();
        if n == 0 {
            return;
        }
        read.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&read).into_owned();
        let Some((head, sent)) = text.split_once("\r\n\r\n") else {
            continue;
        };
        let header = |name: &str| {
            head.lines()
                .filter_map(|l| l.split_once(": "))
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map_or("", |(_, v)| v)
        };
        if sent.len() < header("content-length").parse().unwrap_or(0) {
            continue;
        }
        let line = head.lines().next().unwrap().trim_end_matches(" HTTP/1.1");
        log.lock()
            .unwrap()
            .push(format!("{line} | {} | {sent}", header("authorization")));
        let version =
            versions(line).map_or_else(String::new, |v| format!("x-kanidm-version: {v}\r\n"));
        let reply = format!(
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\n{version}\
             content-length: {}\r\nconnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(reply.as_bytes()).await.unwrap();
        return;
    }
}

#[tokio::test]
async fn every_call_uses_the_route_body_and_token_of_rest_v1() {
    let (api, log) = server(200, "null").await;
    let ada = ["ada@idm.test".to_string()];
    assert!(api.group("g1").await.unwrap().is_none());
    api.create_group("g1").await.unwrap();
    api.set_description("g1", "Club").await.unwrap();
    api.set_members("g1", &ada).await.unwrap();
    api.add_members("g1", &ada).await.unwrap();
    api.remove_members("g1", &ada).await.unwrap();
    assert!(api.delete_group("g1").await.unwrap());
    let auth = format!("Bearer {SECRET}");
    let want = [
        ("GET /v1/group/g1", ""),
        ("POST /v1/group", r#"{"attrs":{"name":["g1"]}}"#),
        ("PUT /v1/group/g1/_attr/description", r#"["Club"]"#),
        ("PUT /v1/group/g1/_attr/member", r#"["ada@idm.test"]"#),
        ("POST /v1/group/g1/_attr/member", r#"["ada@idm.test"]"#),
        ("DELETE /v1/group/g1/_attr/member", r#"["ada@idm.test"]"#),
        ("DELETE /v1/group/g1", "[]"),
    ];
    let want: Vec<_> = want.map(|(r, b)| format!("{r} | {auth} | {b}")).into();
    assert_eq!(*log.lock().unwrap(), want);
}

#[tokio::test]
async fn search_reads_a_list_of_entries() {
    let (api, log) = server(200, r#"[{"attrs":{"name":["fsg-x"]}}]"#).await;
    let found = api.search_groups("fsg-").await.unwrap();
    assert_eq!(found[0].attrs["name"], ["fsg-x"]);
    assert!(log.lock().unwrap()[0].starts_with("GET /v1/group/_search/fsg- |"));
}

#[tokio::test]
async fn failures_name_the_route_and_never_the_token() {
    let (api, _) = server(409, "null").await;
    let error = api.create_group("g1").await.unwrap_err();
    assert!(
        matches!(&error, Error::Status { status: 409, route, .. } if route == "POST /v1/group")
    );
    assert!(!format!("{error} {error:?} {api:?}").contains(SECRET));
    let (api, _) = server(200, "not json").await;
    let error = api.group("g1").await.unwrap_err();
    assert!(matches!(error, Error::Decode { .. }), "{error}");
    assert!(!format!("{error:?}").contains(SECRET));
}

#[tokio::test]
async fn deleting_an_absent_group_is_not_an_error() {
    let (api, _) = server(404, "null").await;
    assert!(!api.delete_group("nope").await.unwrap());
}

#[tokio::test]
async fn an_id_that_would_change_the_route_is_refused_before_sending() {
    let (api, log) = server(200, "null").await;
    for bad in ["", ".", "..", "a/b", "a\\b", "a?x=1", "a#b", "a b", "a%2fb"] {
        assert!(
            matches!(api.group(bad).await, Err(Error::BadId(_))),
            "{bad:?}"
        );
    }
    assert!(log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_an_https_server_root_and_a_pem_ca_are_accepted() {
    let token = || Token::new(SECRET);
    for url in [
        "http://idm.example.org",
        "idm.example.org",
        "https://",
        "https://idm.example.org/prefix",
        "https://user:pw@idm.example.org",
    ] {
        let made = UpstreamGroups::new(url, token(), None).await;
        assert!(matches!(made, Err(Error::Setup(_))), "{url}");
    }
    let not_pem = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let made = UpstreamGroups::new("https://idm.example.org", token(), Some(not_pem)).await;
    assert!(matches!(made, Err(Error::Setup(_))));
    // A good URL gets as far as asking for the version; nothing listens on this port.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("https://{}", closed.local_addr().unwrap());
    drop(closed);
    let error = UpstreamGroups::new(&url, token(), None).await.unwrap_err();
    assert!(matches!(error, Error::Transport(_)), "{error}");
    assert!(!format!("{error} {error:?} {:?}", token()).contains(SECRET));
}

#[tokio::test]
async fn another_or_no_server_version_is_an_error_not_a_process_exit() {
    let others: [(Versions, &str); 2] = [(|_| Some("1.12.0"), "1.12.0"), (|_| None, "unknown")];
    for (versions, shown) in others {
        let (client, base, log) = listen(200, "true", versions).await;
        let made = UpstreamGroups::connect(client, base, Token::new(SECRET)).await;
        let Err(Error::Setup(text)) = made else {
            panic!("{shown}: {made:?}");
        };
        assert!(text.contains(shown) && text.contains(VERSION), "{text}");
        // Asked once, without the token.
        assert_eq!(*log.lock().unwrap(), ["GET /status |  | "]);
    }
}

/// Upstream checks only the first response it sees itself; that one must be spent in `connect`.
#[tokio::test]
async fn a_later_answer_without_a_version_cannot_end_the_process() {
    let versions: Versions = |line| line.ends_with("/status").then_some(VERSION);
    let (client, base, log) = listen(200, "true", versions).await;
    let api = UpstreamGroups::connect(client, base, Token::new(SECRET))
        .await
        .unwrap();
    assert!(!format!("{api:?}").contains(SECRET));
    // The answerer's `true` is no answer to a create: an error value, and we are still here.
    let error = api.create_group("g1").await.unwrap_err();
    assert!(matches!(error, Error::Decode { .. }), "{error}");
    let log = log.lock().unwrap();
    assert!(log.last().unwrap().starts_with("POST /v1/group |"));
    assert!(
        log.iter()
            .all(|l| !l.contains("/status") || !l.contains(SECRET))
    );
}

#[tokio::test]
async fn an_account_is_read_by_uuid_and_only_that_entry_counts() {
    const ID: &str = "00000000-0000-4000-8000-0000000000aa";
    let body =
        r#"{"attrs":{"uuid":["00000000-0000-4000-8000-0000000000aa"],"spn":["ada@idm.test"]}}"#;
    let (api, log) = server(200, body).await;
    let spn = api.spn_of(ID.parse().unwrap()).await.unwrap();
    assert_eq!(spn.as_deref(), Some("ada@idm.test"));
    assert!(log.lock().unwrap()[0].starts_with(&format!("GET /v1/person/{ID} |")));
    let error = api.spn_of(uuid::Uuid::from_u128(1)).await.unwrap_err();
    assert!(matches!(error, Error::Decode { .. }), "{error}");
    let (api, _) = server(200, "null").await;
    assert_eq!(api.spn_of(ID.parse().unwrap()).await.unwrap(), None);
}

#[test]
fn the_pin_is_exactly_the_version_the_check_expects() {
    let manifest = include_str!("../../Cargo.toml");
    for name in ["kanidm_client", "kanidm_proto"] {
        let pin = format!("\n{name} = \"={VERSION}\"\n");
        assert!(
            manifest.contains(&pin),
            "{name} is not pinned to ={VERSION}"
        );
    }
}
