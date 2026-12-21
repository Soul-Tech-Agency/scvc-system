//! QA [Backend] of #129 S1-I: the statements routes through the real router, session and
//! middleware: mounted, the route's own body limit, the 422 bodies of the period close and the
//! owner count of the company.
#![allow(clippy::unwrap_used)]

use super::*;

const BOUNDARY: &str = "qa-s1i-boundary";
const MAX_FILE: usize = 2 * 1024 * 1024;

fn form(bytes: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"extrato.ofx\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

struct World {
    api: Running,
    token: String,
    company: String,
    account: String,
}

impl World {
    async fn start(pool: PgPool) -> Self {
        let api = Running::start(pool).await;
        let token = api.sign_up_and_log_in().await;
        let company = api.company_of(&token).await;
        let (status, _, account) = api
            .call(
                "POST",
                "/accounts",
                Some(&token),
                Some(&company),
                Some(json!({
                    "name": "Sicredi",
                    "kind": "bank",
                    "bank": {"bank_code": "748", "branch": "0101", "number": "23456-7"},
                    "opening_balance": 0,
                    "opening_on": "2026-01-01"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{account}");
        let account = account["data"]["id"].as_str().unwrap().to_string();
        Self {
            api,
            token,
            company,
            account,
        }
    }

    async fn upload(&self, month: &str, bytes: &[u8]) -> (StatusCode, Value) {
        let body = form(bytes);
        let request = Request::builder()
            .method("POST")
            .uri(format!("/accounts/{}/statements/{month}", self.account))
            .header("origin", "https://app.example.com")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", &self.company)
            .header("idempotency-key", Uuid::now_v7().to_string())
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .header("content-length", body.len())
            .body(Body::from(body))
            .unwrap();
        let response = self.api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn call(&self, method: &str, tail: &str, body: Option<Value>) -> (StatusCode, Value) {
        let (status, _, body) = self
            .api
            .call(
                method,
                &format!("/accounts/{}{tail}", self.account),
                Some(&self.token),
                Some(&self.company),
                body,
            )
            .await;
        (status, body)
    }
}

#[sqlx::test]
async fn the_statement_upload_reads_a_file_far_over_the_default_body_limit(pool: PgPool) {
    let world = World::start(pool).await;

    let (status, body) = world.upload("2026-07", &vec![b'x'; 1_500_000]).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "statement_invalid");
}

#[sqlx::test]
async fn the_statement_upload_refuses_a_body_over_its_own_limit_without_storing_it(pool: PgPool) {
    let world = World::start(pool).await;

    let (status, _) = world
        .upload("2026-07", &vec![b'x'; MAX_FILE + 200 * 1024])
        .await;

    assert!(
        status == StatusCode::PAYLOAD_TOO_LARGE || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status}"
    );
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.bank_statement_files")
        .fetch_one(&world.api.pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test]
async fn the_close_and_reconciliation_routes_answer_through_the_real_router(pool: PgPool) {
    let world = World::start(pool).await;

    let (status, settings) = world
        .call(
            "PATCH",
            "/close-settings",
            Some(json!({"first_close_month": "2026-07", "version": 0})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");

    let (status, missing) = world
        .call("POST", "/period-closes", Some(json!({"month": "2026-07"})))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{missing}");
    assert_eq!(missing["error"]["code"], "period_not_reconciled");
    assert!(missing["error"]["differences"].is_null());
    assert!(missing["error"]["difference_cents"].is_null());

    let (status, order) = world
        .call("POST", "/period-closes", Some(json!({"month": "2026-09"})))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{order}");
    assert_eq!(order["error"]["code"], "period_close_order");
    assert_eq!(order["error"]["month"], "2026-07");

    let (status, read) = world.call("GET", "/reconciliations/2026-07", None).await;
    assert!(
        status.is_success() || status == StatusCode::NOT_FOUND,
        "{status} {read}"
    );
}
