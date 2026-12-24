#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};

use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const PUBLIC_URL: &str = "http://127.0.0.1/mcp";
const COMPANY: &str = "0190a8a8-7b1c-7c3e-8f00-000000000002";
const PARTNER: &str = "0190a8a8-7b1c-7c3e-8f00-000000000014";
const RESTARTING: &str = "O assistente está reiniciando. Em instantes, envie de novo o lote inteiro, sem mudar nada, com a mesma confirmação, mesmo que ela tenha expirado. O que já foi gravado não se repete. Gere uma nova prévia só dos itens que responderem que a confirmação expirou.";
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

#[derive(Default)]
struct Api {
    holds_employees: bool,
    entered: Notify,
    release: Notify,
    writes_begun: AtomicUsize,
    writes_ended: AtomicUsize,
}

impl Api {
    async fn hold(&self) {
        self.entered.notify_one();
        self.release.notified().await;
    }

    async fn reached(&self) {
        tokio::time::timeout(LIMIT, self.entered.notified())
            .await
            .expect("the call did not reach the API");
    }
}

async fn listen(api: Arc<Api>) -> SocketAddr {
    let before = api.clone();
    let introspection = json!({
        "active": true,
        "sub": "0190a8a8-7b1c-7c3e-8f00-000000000001",
        "company_id": COMPANY,
        "connection_id": "0190a8a8-7b1c-7c3e-8f00-000000000003",
        "scope": "full",
        "aud": PUBLIC_URL,
        "companies": [{ "company_id": COMPANY, "scope": "full" }],
    });
    let companies = json!({ "data": [{
        "id": COMPANY,
        "name": "Fazenda Teste",
        "kind": "farm",
        "scope": "full",
        "owner": true,
    }] });
    let employees = json!({ "data": [], "payroll_record_ids": [], "payroll_category_ids": [] });
    let router = Router::new()
        .route(
            "/oauth/introspect",
            post(move || async move { Json(introspection) }),
        )
        .route(
            "/assistant/companies",
            get(move || async move { Json(companies) }),
        )
        .route(
            "/assistant/employees",
            get(move || async move {
                if before.holds_employees {
                    before.hold().await;
                }
                Json(employees)
            }),
        )
        .route(
            "/partners",
            post(move || async move {
                api.writes_begun.fetch_add(1, SeqCst);
                api.hold().await;
                api.writes_ended.fetch_add(1, SeqCst);
                Json(json!({ "data": { "id": PARTNER } }))
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    address
}

fn two_partners() -> Value {
    let item = json!({ "method": "POST", "path": "/partners", "body": { "name": "Produtor" } });
    json!([item, item])
}

fn apply(mcp: &Mcp, items: Value) -> JoinHandle<reqwest::Result<reqwest::Response>> {
    tokio::spawn(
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
                "params": { "name": "apply_confirmed", "arguments": {
                    "company_id": COMPANY,
                    "confirmation": "scc_test",
                    "items": items,
                } },
            }))
            .send(),
    )
}

async fn answer_of(call: JoinHandle<reqwest::Result<reqwest::Response>>) -> Value {
    let response = call.await.unwrap().unwrap();
    assert_eq!(response.status(), 200);
    let body: Value = response.json().await.unwrap();
    let answer = body["result"]["content"]
        .as_array()
        .and_then(|blocks| blocks.last())
        .and_then(|block| block["text"].as_str())
        .unwrap();
    serde_json::from_str(answer).unwrap()
}

#[tokio::test]
async fn the_server_ends_by_itself_after_sigterm() {
    let mut mcp = Mcp::start(listen(Arc::default()).await);

    mcp.terminate();

    assert_eq!(mcp.ends().await.code(), Some(0));
}

#[tokio::test]
async fn a_batch_in_progress_finishes_its_item_and_starts_no_other_after_sigterm() {
    let api = Arc::new(Api::default());
    let mut mcp = Mcp::start(listen(api.clone()).await);
    let call = apply(&mcp, two_partners());
    api.reached().await;

    mcp.terminate();
    mcp.stops_listening().await;
    api.release.notify_one();

    let answer = answer_of(call).await;
    assert_eq!(answer["items"][0]["status"], "done", "{answer}");
    assert_eq!(answer["items"][1]["status"], "unconfirmed", "{answer}");
    assert_eq!(answer["items"][1]["message"], RESTARTING);
    assert_eq!(api.writes_begun.load(SeqCst), 1);
    assert_eq!(mcp.ends().await.code(), Some(0));
}

#[tokio::test]
async fn a_batch_not_begun_writes_nothing_after_sigterm() {
    let movements = json!([{
        "method": "POST",
        "path": "/movements/batch",
        "body": { "movements": [{}, {}] },
    }]);
    for items in [two_partners(), movements] {
        let api = Arc::new(Api {
            holds_employees: true,
            ..Api::default()
        });
        let mut mcp = Mcp::start(listen(api.clone()).await);
        let call = apply(&mcp, items);
        api.reached().await;

        mcp.terminate();
        mcp.stops_listening().await;
        api.release.notify_one();

        let answer = answer_of(call).await;
        assert_eq!(answer["items"][0]["status"], "unconfirmed", "{answer}");
        assert_eq!(answer["items"][1]["status"], "unconfirmed", "{answer}");
        assert_eq!(api.writes_begun.load(SeqCst), 0);
        assert_eq!(mcp.ends().await.code(), Some(0));
    }
}

#[tokio::test]
async fn a_write_whose_client_left_reaches_the_api_whole_after_sigterm() {
    let api = Arc::new(Api::default());
    let mut mcp = Mcp::start(listen(api.clone()).await);
    let call = apply(&mcp, two_partners());
    api.reached().await;

    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    mcp.terminate();
    mcp.stops_listening().await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    api.release.notify_one();

    assert_eq!(mcp.ends().await.code(), Some(0));
    assert_eq!(api.writes_begun.load(SeqCst), 1);
    assert_eq!(api.writes_ended.load(SeqCst), 1);
}
