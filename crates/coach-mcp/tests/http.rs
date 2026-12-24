//! The server on the network: only on this computer, only with the secret.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use coach_mcp::ServeOptions;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}"#;

/// Posts `initialize` and reads the start of the answer.
async fn post(address: SocketAddr, authorization: Option<&str>) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(address).await?;
    let authorization = authorization
        .map(|value| format!("Authorization: {value}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: {address}\r\n{authorization}\
         Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{INITIALIZE}",
        INITIALIZE.len()
    );
    stream.write_all(request.as_bytes()).await?;
    let mut answer = Vec::new();
    let mut part = [0; 4096];
    while !String::from_utf8_lossy(&answer).contains("instructions")
        && !String::from_utf8_lossy(&answer).contains("401")
    {
        let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut part));
        match read.await.expect("an answer")? {
            0 => break,
            length => answer.extend_from_slice(&part[..length]),
        }
    }
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

#[tokio::test]
async fn it_listens_on_this_computer_and_asks_for_the_secret() {
    let root = tempfile::tempdir().unwrap();
    let app = common::open(&root);
    let server = coach_mcp::serve(app.clone(), ServeOptions::default())
        .await
        .unwrap();
    let address = server.address();
    assert!(address.ip().is_loopback() && address.port() != 0);
    let endpoint = server.endpoint().clone();
    assert_eq!(endpoint.url, format!("http://{address}/mcp"));
    assert_eq!(endpoint.secret.len(), 32);
    assert!(!format!("{server:?}").contains(&endpoint.secret));

    for wrong in [
        None,
        Some("Bearer wrong".to_owned()),
        Some(endpoint.secret.clone()),
        Some(format!("Bearer {}x", endpoint.secret)),
    ] {
        let answer = post(address, wrong.as_deref()).await.unwrap();
        assert!(answer.starts_with("HTTP/1.1 401"), "{wrong:?}: {answer}");
    }
    let right = format!("Bearer {}", endpoint.secret);
    let answer = post(address, Some(&right)).await.unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer.contains("You are the rider's cycling coach"),
        "{answer}"
    );

    // Each run has its own secret and port.
    let other = coach_mcp::serve(app, ServeOptions::default())
        .await
        .unwrap();
    assert_ne!(other.endpoint().secret, endpoint.secret);

    server.stop();
    let mut is_closed = false;
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        if TcpStream::connect(address).await.is_err() {
            is_closed = true;
            break;
        }
    }
    assert!(is_closed);
}
