use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use tower::ServiceExt;
use utoipa::OpenApi;
use uuid::Uuid;

use super::{StatementsApiDoc, statements_router};
use crate::application::ports::fakes::member_directory::FakeMemberDirectory;
use crate::application::ports::fakes::owner_count::FakeOwnerCount;
use crate::application::ports::fakes::partner_directory::FakePartnerDirectory;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{date, member, owner};
use crate::enterprise::entities::account::{Account, BankDetails};
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;
use crate::infra::database::repositories;
use crate::infra::database::testing::migrate;

const SAMPLE: &[u8] = include_bytes!("../../../tests/fixtures/ofx/sicredi-2026-07-single-fee.ofx");
const BOUNDARY: &str = "StBoundary";
const DIGITS: &str = "0000000101234567";
const RECONCILE: &str = "bank_statement:reconcile";
const UPLOAD: &str = "bank_statement:create";
const READS: [&str; 2] = ["transaction:read", "account:read"];

fn ofx() -> Vec<u8> {
    String::from_utf8(SAMPLE.to_vec())
        .unwrap()
        .replacen("0000000000000000", DIGITS, 1)
        .into_bytes()
}

fn ofx_without_ledger() -> Vec<u8> {
    String::from_utf8(ofx())
        .unwrap()
        .replacen(
            "<LEDGERBAL>\n<BALAMT>395</BALAMT>\n<DTASOF>20260731000000</DTASOF>\n</LEDGERBAL>\n",
            "",
            1,
        )
        .into_bytes()
}

fn form(file: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"extrato.ofx\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn action(id: Uuid) -> ActionPerformed {
    ActionPerformed::new(&Caller::system(None), "finance.test", "account", id)
}

struct Api {
    pool: PgPool,
    company_id: Uuid,
    account: Account,
    category: Category,
}

impl Api {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let company_id = Uuid::now_v7();
        let account = Account::new(
            company_id,
            "Sicredi",
            AccountKind::Bank,
            Some(BankDetails::new("748", "0101", "23456-7").unwrap()),
            0,
            date("2026-01-01"),
        )
        .unwrap();
        let category = Category::new(company_id, "Tarifas", CategoryKind::Expense).unwrap();
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        changes.categories.push(Stored::New(category.clone()));
        assert!(
            repositories(pool)
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        Self {
            pool: pool.clone(),
            company_id,
            account,
            category,
        }
    }

    async fn transaction(&self, direction: CashDirection, amount: i64, on: &str) -> Transaction {
        let transaction = Transaction::new(TransactionDraft {
            company_id: self.company_id,
            account_id: self.account.id(),
            direction,
            amount,
            occurred_on: date(on),
            description: "Tarifa",
            origin: TransactionOrigin::Manual(self.category.id()),
        })
        .unwrap();
        let mut changes = Changes::audited(action(transaction.id()));
        changes.transactions.push(Stored::New(transaction.clone()));
        assert!(
            repositories(&self.pool)
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        transaction
    }

    fn owner(&self) -> Actor {
        owner(self.company_id)
    }

    fn member(&self, granted: &[&str]) -> Actor {
        member(self.company_id, granted)
    }

    fn key(&self, granted: &[&str]) -> Actor {
        Actor::integration(
            None,
            Uuid::now_v7(),
            self.company_id,
            granted
                .iter()
                .map(|value| value.to_string())
                .collect::<BTreeSet<_>>(),
        )
    }

    fn router(&self) -> axum::Router {
        statements_router(
            self.pool.clone(),
            Arc::new(FakePartnerDirectory::default()),
            Arc::new(FakeMemberDirectory::default()),
            Arc::new(FakeOwnerCount::default()),
        )
    }

    async fn send(&self, actor: &Actor, mut request: Request<Body>) -> (StatusCode, Value) {
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor.clone());
        let response = self.router().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn upload_to(&self, actor: &Actor, path: &str, file: &[u8]) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(form(file)))
            .unwrap();
        self.send(actor, request).await
    }

    async fn upload(&self, actor: &Actor, file: &[u8]) -> (StatusCode, Value) {
        let path = format!("/accounts/{}/statements/2026-07", self.account.id());
        self.upload_to(actor, &path, file).await
    }

    async fn call(
        &self,
        actor: &Actor,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        let body = match body {
            Some(value) => {
                builder = builder.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        self.send(actor, builder.body(body).unwrap()).await
    }

    fn path(&self, tail: &str) -> String {
        format!("/accounts/{}{tail}", self.account.id())
    }

    async fn read(&self, actor: &Actor) -> (StatusCode, Value) {
        self.call(
            actor,
            Method::GET,
            &self.path("/reconciliations/2026-07"),
            None,
        )
        .await
    }

    async fn matching(
        &self,
        actor: &Actor,
        lines: &[Value],
        transactions: &[Uuid],
    ) -> (StatusCode, Value) {
        self.call(
            actor,
            Method::POST,
            &self.path("/reconciliations/2026-07/matches"),
            Some(json!({"line_ids": lines, "transaction_ids": transactions})),
        )
        .await
    }

    async fn close(&self, month: &str) {
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES ($1, $2, $3, $4, $5, now(), 0, 0, 'counted', 0)",
        )
        .bind(Uuid::now_v7())
        .bind(self.company_id)
        .bind(self.account.id())
        .bind(date(month))
        .bind(Uuid::now_v7())
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn rows(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
        )))
        .bind(self.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn code(body: &Value) -> &str {
    body["error"]["code"].as_str().unwrap_or("")
}

fn readers(extra: &[&'static str]) -> Vec<&'static str> {
    let mut granted: Vec<&'static str> = READS.to_vec();
    granted.extend_from_slice(extra);
    granted
}

#[sqlx::test(migrations = false)]
async fn uploads_then_replays_then_replaces_with_the_contract_statuses(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (created, first) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(created, StatusCode::CREATED);
    assert_eq!(first["replaced"], false);
    assert_eq!(first["lines_read"], 1);
    assert_eq!(first["duplicates"], 0);
    assert_eq!(first["dropped_matches"], json!([]));
    assert_eq!(first["data"]["month"], "2026-07");
    assert_eq!(first["data"]["state"], "open");
    let (again, replay) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(again, StatusCode::OK);
    assert_eq!(replay["replaced"], false);
    assert_eq!(api.rows("bank_statements").await, 1);
    let other = String::from_utf8(ofx())
        .unwrap()
        .replace("-52.00", "-53.00")
        .into_bytes();
    let (replaced, second) = api.upload(&api.owner(), &other).await;
    assert_eq!(replaced, StatusCode::OK);
    assert_eq!(second["replaced"], true);
    assert_eq!(api.rows("bank_statement_files").await, 1);
    assert_eq!(api.rows("bank_statement_lines").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_upload_answer_carries_the_reconciliation_only_with_both_reads(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.transaction(CashDirection::Out, 5_200, "2026-07-27")
        .await;
    let (status, plain) = api.upload(&api.member(&[UPLOAD]), &ofx()).await;
    assert_eq!(status, StatusCode::CREATED);
    assert!(plain["data"].is_null());
    assert_eq!(plain["auto_matched"], 1);
    let (_, full) = api
        .upload(&api.member(&readers(&[UPLOAD])), &ofx_without_ledger())
        .await;
    assert!(full["data"].is_object());
    assert_eq!(full["data"]["matched"][0]["kind"], "automatic");
}

#[sqlx::test(migrations = false)]
async fn refuses_who_may_not_upload_before_reading_the_body(pool: PgPool) {
    let api = Api::new(&pool).await;
    for actor in [
        api.member(&[RECONCILE]),
        api.member(&readers(&[])),
        api.key(&[UPLOAD]),
        api.owner().with_assistant_connection(Uuid::now_v7()),
    ] {
        let (status, body) = api.upload(&actor, &ofx()).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    }
    assert_eq!(api.rows("bank_statements").await, 0);
}

#[sqlx::test(migrations = false)]
async fn refuses_a_bad_month_path_a_missing_part_and_an_unknown_account(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = api.owner();
    let bad = format!("/accounts/{}/statements/2026-7", api.account.id());
    assert_eq!(
        api.upload_to(&owner, &bad, &ofx()).await.0,
        StatusCode::BAD_REQUEST
    );
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/accounts/{}/statements/2026-07", api.account.id()))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(Body::from(format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"other\"\r\n\r\nx\r\n--{BOUNDARY}--\r\n"
        )))
        .unwrap();
    assert_eq!(api.send(&owner, request).await.0, StatusCode::BAD_REQUEST);
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("/accounts/{}/statements/2026-07", api.account.id()))
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap();
    assert_eq!(api.send(&owner, request).await.0, StatusCode::BAD_REQUEST);
    let unknown = format!("/accounts/{}/statements/2026-07", Uuid::now_v7());
    let (status, body) = api.upload_to(&owner, &unknown, &ofx()).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    assert_eq!(api.rows("bank_statements").await, 0);
}

#[sqlx::test(migrations = false)]
async fn answers_the_statement_refusals_as_422_with_their_codes(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = api.owner();
    let (status, body) = api.upload(&owner, b"not an ofx at all").await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "statement_invalid")
    );
    assert_eq!(
        body["error"]["message"],
        "Não foi possível ler o extrato: o arquivo não é um OFX."
    );
    let wrong = String::from_utf8(ofx())
        .unwrap()
        .replace(DIGITS, "0000000109999999")
        .into_bytes();
    let (status, body) = api.upload(&owner, &wrong).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "statement_wrong_account")
    );
    assert!(!body.to_string().contains("9999999"));
    let short = String::from_utf8(ofx())
        .unwrap()
        .replace("<DTEND>20260731000000", "<DTEND>20260730000000")
        .into_bytes();
    let (status, body) = api.upload(&owner, &short).await;
    assert_eq!(
        (status, code(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "statement_incomplete_period"
        )
    );
    let this_month = crate::enterprise::value_objects::calendar::today()
        .format("%Y-%m")
        .to_string();
    let path = format!("/accounts/{}/statements/{this_month}", api.account.id());
    let (status, body) = api.upload_to(&owner, &path, &ofx()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_not_ended")
    );
    assert_eq!(api.rows("bank_statements").await, 0);
    assert_eq!(api.rows("bank_statement_files").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_file_over_2_mb_is_refused_storing_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let mut within_the_route = ofx();
    within_the_route.resize(2 * 1024 * 1024 + 1, b' ');
    let (status, body) = api.upload(&api.owner(), &within_the_route).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "statement_invalid")
    );
    assert_eq!(
        body["error"]["message"],
        "Não foi possível ler o extrato: o arquivo passa de 2 MB."
    );
    let mut beyond = ofx();
    beyond.resize(3 * 1024 * 1024, b' ');
    let (status, _) = api.upload(&api.owner(), &beyond).await;
    assert!(
        status == StatusCode::PAYLOAD_TOO_LARGE || status == StatusCode::UNPROCESSABLE_ENTITY,
        "{status}"
    );
    assert_eq!(api.rows("bank_statement_files").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_file_of_exactly_2_mb_is_read(pool: PgPool) {
    let api = Api::new(&pool).await;
    let mut exact = ofx();
    exact.resize(2 * 1024 * 1024, b' ');
    let (status, body) = api.upload(&api.owner(), &exact).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
}

#[sqlx::test(migrations = false)]
async fn reads_the_reconciliation_with_the_contract_statuses(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.transaction(CashDirection::Out, 5_200, "2026-07-27")
        .await;
    api.transaction(CashDirection::In, 700, "2026-07-02").await;
    api.upload(&api.owner(), &ofx()).await;
    let (status, body) = api.read(&api.owner()).await;
    assert_eq!(status, StatusCode::OK);
    let data = &body["data"];
    assert_eq!(
        data["matched_total"],
        json!({"count": 1, "total_cents": -5200})
    );
    assert_eq!(data["missing_in_statement_total"]["count"], 1);
    assert_eq!(data["balances"]["statement_cents"], 39_500);
    assert_eq!(data["balances"]["system_cents"], -4_500);
    assert_eq!(data["balances"]["difference_cents"], 44_000);
    assert_eq!(data["can_close"]["ok"], false);
    assert_eq!(data["can_close"]["reason"], "first_close_month_missing");
    assert!(data["close"].is_null() && data["reopen_preview"].is_null());
    assert_eq!(data["owner_count"], 1);
    for granted in [readers(&[RECONCILE]), readers(&[UPLOAD])] {
        assert_eq!(api.read(&api.member(&granted)).await.0, StatusCode::OK);
    }
    for actor in [
        api.member(&[RECONCILE, "account:read"]),
        api.member(&[RECONCILE, "transaction:read"]),
        api.member(&READS),
        api.key(&readers(&[RECONCILE])),
        api.owner().with_assistant_connection(Uuid::now_v7()),
    ] {
        assert_eq!(api.read(&actor).await.0, StatusCode::FORBIDDEN);
    }
    let other = Api::new(&pool).await;
    let (status, body) = other
        .call(
            &other.owner(),
            Method::GET,
            &api.path("/reconciliations/2026-07"),
            None,
        )
        .await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    let (status, body) = api
        .call(
            &api.owner(),
            Method::GET,
            &api.path("/reconciliations/2999-01"),
            None,
        )
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_not_ended")
    );
    let (status, _) = api
        .call(
            &api.owner(),
            Method::GET,
            &api.path("/reconciliations/2026-7"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[sqlx::test(migrations = false)]
async fn matches_by_hand_resends_and_undoes_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    let first = api
        .transaction(CashDirection::Out, 3_000, "2026-07-27")
        .await;
    let second = api
        .transaction(CashDirection::Out, 2_200, "2026-07-27")
        .await;
    api.upload(&api.owner(), &ofx()).await;
    let (_, read) = api.read(&api.owner()).await;
    let line = read["data"]["missing_in_system"][0]["id"].clone();
    let reconciler = api.member(&readers(&[RECONCILE]));
    let (status, body) = api
        .matching(
            &reconciler,
            std::slice::from_ref(&line),
            &[first.id(), second.id()],
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let found = &body["data"]["matched"][0];
    assert_eq!(found["kind"], "manual");
    assert_eq!(found["lines"].as_array().unwrap().len(), 1);
    assert_eq!(found["transactions"].as_array().unwrap().len(), 2);
    assert_eq!(body["data"]["missing_in_statement"], json!([]));
    let match_id = found["match_id"].as_str().unwrap().to_string();
    let (status, body) = api
        .matching(
            &reconciler,
            std::slice::from_ref(&line),
            &[first.id(), second.id()],
        )
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "already_matched")
    );
    assert_eq!(api.rows("statement_matches").await, 1);
    let path = api.path(&format!("/reconciliations/2026-07/matches/{match_id}"));
    let (status, body) = api.call(&reconciler, Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["matched"], json!([]));
    assert_eq!(api.rows("statement_matches").await, 0);
    let (status, body) = api.call(&reconciler, Method::DELETE, &path, None).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
}

#[sqlx::test(migrations = false)]
async fn refuses_a_bad_match_with_its_status_and_code(pool: PgPool) {
    let api = Api::new(&pool).await;
    let small = api
        .transaction(CashDirection::Out, 3_000, "2026-07-27")
        .await;
    api.upload(&api.owner(), &ofx()).await;
    let (_, read) = api.read(&api.owner()).await;
    let line = read["data"]["missing_in_system"][0]["id"].clone();
    let owner = api.owner();
    let (status, body) = api
        .matching(&owner, std::slice::from_ref(&line), &[small.id()])
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "match_totals_differ")
    );
    assert_eq!(
        body["error"]["message"],
        "Os valores não batem: extrato -R$ 52,00, sistema -R$ 30,00."
    );
    let (status, body) = api
        .matching(&owner, &[json!(Uuid::now_v7())], &[small.id()])
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    let (status, body) = api.matching(&owner, &[], &[small.id()]).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    let path = api.path("/reconciliations/2026-07/matches");
    for bad in [
        json!({"line_ids": [line], "transaction_ids": [small.id()], "extra": 1}),
        json!({"line_ids": "x", "transaction_ids": []}),
        json!({"line_ids": [line]}),
    ] {
        let (status, _) = api.call(&owner, Method::POST, &path, Some(bad)).await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
            "{status}"
        );
    }
    for actor in [
        api.member(&readers(&[UPLOAD])),
        api.member(&[RECONCILE, "account:read"]),
        api.key(&readers(&[RECONCILE])),
    ] {
        let (status, _) = api
            .matching(&actor, std::slice::from_ref(&line), &[small.id()])
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    assert_eq!(api.rows("statement_matches").await, 0);
}

#[sqlx::test(migrations = false)]
async fn undoing_an_automatic_match_excludes_the_pair_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.transaction(CashDirection::Out, 5_200, "2026-07-27")
        .await;
    api.upload(&api.owner(), &ofx()).await;
    let (_, read) = api.read(&api.owner()).await;
    let automatic = &read["data"]["matched"][0];
    assert_eq!(automatic["kind"], "automatic");
    let line_id = automatic["match_id"].as_str().unwrap();
    let path = api.path(&format!("/reconciliations/2026-07/matches/{line_id}"));
    let (status, body) = api.call(&api.owner(), Method::DELETE, &path, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["matched"], json!([]));
    assert_eq!(
        body["data"]["missing_in_system"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        body["data"]["missing_in_statement"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(api.rows("statement_auto_exclusions").await, 1);
    let (_, again) = api.read(&api.owner()).await;
    assert_eq!(again["data"]["matched"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_closed_period_refuses_match_undo_and_balance_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    let tx = api
        .transaction(CashDirection::Out, 5_200, "2026-07-27")
        .await;
    api.upload(&api.owner(), &ofx_without_ledger()).await;
    let (_, read) = api.read(&api.owner()).await;
    let line = read["data"]["matched"][0]["match_id"].clone();
    api.close("2026-07-01").await;
    let (status, body) = api
        .matching(&api.owner(), std::slice::from_ref(&line), &[tx.id()])
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    assert_eq!(
        body["error"]["message"],
        "A conta Sicredi está fechada em 07/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    let path = api.path(&format!(
        "/reconciliations/2026-07/matches/{}",
        line.as_str().unwrap()
    ));
    let (status, body) = api.call(&api.owner(), Method::DELETE, &path, None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    let (status, body) = api
        .call(
            &api.owner(),
            Method::PUT,
            &api.path("/statements/2026-07/balance"),
            Some(json!({"balance_cents": 5})),
        )
        .await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    let (status, body) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_closed")
    );
    assert_eq!(api.rows("statement_auto_exclusions").await, 0);
    let (_, closed) = api.read(&api.owner()).await;
    assert_eq!(closed["data"]["state"], "closed");
    assert!(closed["data"]["close"].is_object());
    assert_eq!(
        closed["data"]["reopen_preview"]["account_months"],
        json!(["2026-07"])
    );
}

#[sqlx::test(migrations = false)]
async fn types_the_balance_and_answers_by_permission(pool: PgPool) {
    let api = Api::new(&pool).await;
    let path = api.path("/statements/2026-07/balance");
    let body = Some(json!({"balance_cents": 11_880_000}));
    let (status, missing) = api
        .call(&api.owner(), Method::PUT, &path, body.clone())
        .await;
    assert_eq!(
        (status, code(&missing)),
        (StatusCode::NOT_FOUND, "not_found")
    );
    api.upload(&api.owner(), &ofx_without_ledger()).await;
    let (status, plain) = api
        .call(&api.member(&[UPLOAD]), Method::PUT, &path, body.clone())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(plain["data"].is_null());
    let (status, full) = api
        .call(&api.owner(), Method::PUT, &path, body.clone())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(full["data"]["balances"]["statement_cents"], 11_880_000);
    assert_eq!(full["data"]["statement"]["balance_source"], "typed");
    for actor in [
        api.member(&readers(&[])),
        api.key(&[UPLOAD]),
        api.owner().with_assistant_connection(Uuid::now_v7()),
    ] {
        let (status, _) = api.call(&actor, Method::PUT, &path, body.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, over) = api
        .call(
            &api.owner(),
            Method::PUT,
            &path,
            Some(json!({"balance_cents": 10_000_000_000_001_i64})),
        )
        .await;
    assert_eq!(
        (status, code(&over)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    api.upload(&api.owner(), &ofx()).await;
    let (status, refused) = api.call(&api.owner(), Method::PUT, &path, body).await;
    assert_eq!(
        (status, code(&refused)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
}

#[test]
fn the_openapi_lists_every_statement_route_with_its_statuses() {
    let spec = serde_json::to_value(StatementsApiDoc::openapi()).unwrap();
    let paths = &spec["paths"];
    let expect = [
        (
            "/accounts/{id}/statements/{month}",
            "post",
            vec![
                "200", "201", "400", "401", "403", "404", "409", "422", "500", "503",
            ],
        ),
        (
            "/accounts/{id}/statements/{month}/balance",
            "put",
            vec!["200", "400", "401", "403", "404", "409", "422", "500"],
        ),
        (
            "/accounts/{id}/reconciliations/{month}",
            "get",
            vec!["200", "400", "401", "403", "404", "422", "500", "503"],
        ),
        (
            "/accounts/{id}/reconciliations/{month}/matches",
            "post",
            vec!["201", "400", "401", "403", "404", "409", "422", "500"],
        ),
        (
            "/accounts/{id}/reconciliations/{month}/matches/{match_id}",
            "delete",
            vec!["200", "400", "401", "403", "404", "409", "422", "500"],
        ),
    ];
    for (path, method, statuses) in expect {
        let responses = &paths[path][method]["responses"];
        assert!(responses.is_object(), "{method} {path}");
        for status in statuses {
            assert!(responses[status].is_object(), "{method} {path} {status}");
        }
    }
}
