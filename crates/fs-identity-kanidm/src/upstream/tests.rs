//! The adapter over upstream's client, against an in-process answerer on 127.0.0.1 (plain HTTP,
//! only reachable from here: the public constructor refuses it).
//!
//! Pattern: Test Double — the answerer records what upstream's client really sends.

use std::sync::{Arc, Mutex};

use kanidm_client::KanidmClientBuilder;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use super::UpstreamGroups;
use crate::api::GroupApi;
use crate::error::Error;
use crate::token::Token;

const SECRET: &str = "super-secret-value";
/// Upstream's debug builds end the process if the server's version differs from the client's.
const VERSION: &str = "1.12.2";

type Log = Arc<Mutex<Vec<String>>>;

/// Answers every request with `status` and `body`; records "METHOD path | authorization | body".
async fn server(status: u16, body: &'static str) -> (UpstreamGroups, Log) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let log = Log::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(answer(stream, status, body, seen.clone()));
        }
    });
    let client = KanidmClientBuilder::new()
        .address(base.clone())
        .no_proxy()
        .build()
        .unwrap();
    client.set_token(SECRET.into()).await;
    (UpstreamGroups::over(client, base), log)
}

async fn answer(mut stream: TcpStream, status: u16, body: &str, log: Log) {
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
        let reply = format!(
            "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\nx-kanidm-version: {VERSION}\r\n\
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
    let made = UpstreamGroups::new("https://idm.example.org", token(), None)
        .await
        .unwrap();
    assert!(!format!("{made:?} {:?}", token()).contains(SECRET));
}
