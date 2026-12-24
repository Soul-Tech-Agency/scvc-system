#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

const PUBLIC_URL: &str = "http://127.0.0.1/mcp";
const COMPANY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000002";
const LIMIT: Duration = Duration::from_secs(10);

struct Mcp {
    process: Child,
    address: SocketAddr,
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Mcp {
    fn start(api: SocketAddr) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_mcp"))
            .env("BIND_ADDRESS", "127.0.0.1:0")
            .env("MCP_PUBLIC_URL", PUBLIC_URL)
            .env("API_INTERNAL_URL", format!("http://{api}"))
            .env("API_PUBLIC_URL", "https://api.example.com")
            .env(
                "MCP_INTROSPECTION_SECRET",
                "test-introspection-secret-0123456789",
            )
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(process.stdout.take().unwrap());
        let (found, address) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some((_, address)) = line.split_once("listening address=") {
                    let _ = found.send(address.trim().parse().unwrap());
                }
            }
        });
        let address = address.recv_timeout(LIMIT);
        let mut mcp = Self {
            process,
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
        };
        mcp.address = address.expect("the server did not start");
        mcp
    }

    fn terminate(&self) {
        let sent = Command::new("kill")
            .args(["-TERM", &self.process.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }

    async fn stops_listening(&self) {
        let start = Instant::now();
        while TcpStream::connect(self.address).await.is_ok() {
            assert!(start.elapsed() < LIMIT, "the server is still listening");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn ends(&mut self) -> ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = self.process.try_wait().unwrap() {
                return status;
            }
            assert!(start.elapsed() < LIMIT, "the server is still running");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

async fn api(entered: Arc<Notify>, release: Arc<Notify>) -> SocketAddr {
    let introspection = json!({
        "active": true,
        "sub": "0190a8a8-7b1c-7c3e-8f00-000000000001",
        "company_id": COMPANY,
        "connection_id": "0190a8a8-7b1c-7c3e-8f00-000000000003",
        "scope": "read",
        "aud": PUBLIC_URL,
        "companies": [{ "company_id": COMPANY, "scope": "read" }],
    });
    let router = Router::new()
        .route(
            "/oauth/introspect",
            post(move || async move { Json(introspection) }),
        )
        .route(
            "/assistant/companies",
            get(move || async move {
                entered.notify_one();
                release.notified().await;
                Json(json!({ "data": [{
                    "id": COMPANY,
                    "name": "Fazenda Teste",
                    "kind": "farm",
                    "scope": "read",
                    "owner": true,
                }] }))
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

#[tokio::test]
async fn the_server_ends_by_itself_after_sigterm() {
    let api = api(Arc::default(), Arc::default()).await;
    let mut mcp = Mcp::start(api);

    mcp.terminate();

    assert_eq!(mcp.ends().await.code(), Some(0));
}

#[tokio::test]
async fn a_call_in_progress_finishes_after_sigterm() {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let api = api(entered.clone(), release.clone()).await;
    let mut mcp = Mcp::start(api);
    let call = tokio::spawn(
        reqwest::Client::new()
            .post(format!("http://{}/mcp", mcp.address))
            .header("host", "127.0.0.1")
            .header("accept", "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-06-18")
            .bearer_auth("sca_test")
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "list_companies", "arguments": {} },
            }))
            .send(),
    );
    tokio::time::timeout(LIMIT, entered.notified())
        .await
        .expect("the call did not reach the API");

    mcp.terminate();
    mcp.stops_listening().await;
    assert!(mcp.process.try_wait().unwrap().is_none());
    release.notify_one();

    let response = call.await.unwrap().unwrap();
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    assert!(body.to_string().contains("Fazenda Teste"), "{body}");
    assert_eq!(mcp.ends().await.code(), Some(0));
}
