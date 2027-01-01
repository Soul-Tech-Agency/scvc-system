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
use crate::application::ports::fakes::planting_directory::FakePlantingDirectory;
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

mod post_line;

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
            "<LEDGERBAL>\n<BALAMT>437</BALAMT>\n<DTASOF>20260731000000</DTASOF>\n</LEDGERBAL>\n",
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
    plantings: Arc<FakePlantingDirectory>,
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
            plantings: Arc::new(FakePlantingDirectory::default()),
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
            self.plantings.clone(),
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
        .replace("-47.00", "-53.00")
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
    api.transaction(CashDirection::Out, 4_700, "2026-07-27")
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
    api.transaction(CashDirection::Out, 4_700, "2026-07-27")
        .await;
    api.transaction(CashDirection::In, 700, "2026-07-02").await;
    api.upload(&api.owner(), &ofx()).await;
    let (status, body) = api.read(&api.owner()).await;
    assert_eq!(status, StatusCode::OK);
    let data = &body["data"];
    assert_eq!(
        data["matched_total"],
        json!({"count": 1, "total_cents": -4700})
    );
    assert_eq!(data["missing_in_statement_total"]["count"], 1);
    assert_eq!(data["balances"]["statement_cents"], 43_700);
    assert_eq!(data["balances"]["system_cents"], -4_000);
    assert_eq!(data["balances"]["difference_cents"], 47_700);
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
        .transaction(CashDirection::Out, 1_700, "2026-07-27")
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
        "Os valores não batem: extrato -R$ 47,00, sistema -R$ 30,00."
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
    api.transaction(CashDirection::Out, 4_700, "2026-07-27")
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
        .transaction(CashDirection::Out, 4_700, "2026-07-27")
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
            "/accounts/{id}/reconciliations/{month}/lines/{line_id}/transaction",
            "post",
            vec![
                "200", "201", "400", "401", "403", "404", "409", "422", "500", "503",
            ],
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

const JUNE: &str = "2026-06";
const REASON: &str = "Nota de junho chegou atrasada.";

impl Api {
    async fn settings(&self, actor: &Actor, body: Value) -> (StatusCode, Value) {
        self.call(
            actor,
            Method::PATCH,
            &self.path("/close-settings"),
            Some(body),
        )
        .await
    }

    async fn without_statement_from_june(&self) {
        let (status, body) = self
            .settings(
                &self.owner(),
                json!({"statement_mode": "without_statement", "first_close_month": JUNE, "version": 0}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn close_month(
        &self,
        actor: &Actor,
        month: &str,
        counted: Option<i64>,
    ) -> (StatusCode, Value) {
        let mut body = json!({"month": month});
        if let Some(cents) = counted {
            body["counted_balance_cents"] = json!(cents);
        }
        self.call(
            actor,
            Method::POST,
            &self.path("/period-closes"),
            Some(body),
        )
        .await
    }

    async fn reopen_month(&self, actor: &Actor, month: &str, reason: &str) -> (StatusCode, Value) {
        self.call(
            actor,
            Method::POST,
            &self.path(&format!("/period-closes/{month}/reopen")),
            Some(json!({"reason": reason})),
        )
        .await
    }

    async fn outbox(&self, event_type: &str) -> Vec<Value> {
        sqlx::query_scalar("SELECT payload FROM outbox.events WHERE event_type = $1 ORDER BY id")
            .bind(event_type)
            .fetch_all(&self.pool)
            .await
            .unwrap()
    }

    async fn audits(&self, action: &str) -> Vec<Value> {
        sqlx::query_scalar(
            "SELECT payload FROM outbox.events WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = $1 ORDER BY id",
        )
        .bind(action)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn live_closes(&self) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.account_period_closes
             WHERE company_id = $1 AND reopened_at IS NULL",
        )
        .bind(self.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn not_owners(api: &Api) -> Vec<Actor> {
    let everything = [
        UPLOAD,
        RECONCILE,
        "account:read",
        "account:update",
        "account:create",
        "transaction:read",
    ];
    vec![
        api.member(&everything),
        api.key(&everything),
        api.owner().with_assistant_connection(Uuid::now_v7()),
    ]
}

#[sqlx::test(migrations = false)]
async fn the_settings_route_saves_versions_and_audits_the_change(pool: PgPool) {
    let api = Api::new(&pool).await;

    let (status, body) = api
        .settings(
            &api.owner(),
            json!({"statement_mode": "without_statement", "first_close_month": JUNE, "version": 0}),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let data = &body["data"];
    assert_eq!(data["id"], json!(api.account.id()));
    assert_eq!(data["statement_mode"], "without_statement");
    assert_eq!(data["first_close_month"], JUNE);
    assert_eq!(data["last_closed_month"], Value::Null);
    assert_eq!(data["close_settings_version"], 1);
    assert!(data.get("first_transaction_on").is_some());
    let (status, second) = api
        .settings(
            &api.owner(),
            json!({"first_close_month": "2026-05", "version": 1}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second["data"]["statement_mode"], "without_statement");
    assert_eq!(second["data"]["first_close_month"], "2026-05");
    assert_eq!(second["data"]["close_settings_version"], 2);
    let audits = api.audits("finance.account_close_settings.update").await;
    assert_eq!(audits.len(), 2);
    let first = &audits[0]["payload"];
    assert_eq!(first["before"]["version"], 0);
    assert_eq!(first["after"]["statement_mode"], "without_statement");
    assert_eq!(first["after"]["first_close_month"], JUNE);
    assert_eq!(first["after"]["version"], 1);
    assert_eq!(audits[1]["payload"]["before"]["first_close_month"], JUNE);
}

#[sqlx::test(migrations = false)]
async fn the_settings_route_answers_409_on_a_stale_version_and_writes_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;

    let (status, body) = api
        .settings(
            &api.owner(),
            json!({"first_close_month": "2026-03", "version": 0}),
        )
        .await;

    assert_eq!((status, code(&body)), (StatusCode::CONFLICT, "conflict"));
    let stored: Option<chrono::NaiveDate> = sqlx::query_scalar(
        "SELECT first_close_month FROM finance.account_close_settings WHERE account_id = $1",
    )
    .bind(api.account.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, Some(date("2026-06-01")));
    assert_eq!(
        api.audits("finance.account_close_settings.update")
            .await
            .len(),
        1
    );
}

#[sqlx::test(migrations = false)]
async fn the_settings_route_is_owner_only_and_hides_other_companies(pool: PgPool) {
    let api = Api::new(&pool).await;
    let body = json!({"statement_mode": "without_statement", "version": 0});

    for actor in not_owners(&api) {
        let (status, answer) = api.settings(&actor, body.clone()).await;
        assert_eq!(
            (status, code(&answer)),
            (StatusCode::FORBIDDEN, "forbidden")
        );
    }
    let (status, answer) = api.settings(&owner(Uuid::now_v7()), body.clone()).await;
    assert_eq!(
        (status, code(&answer)),
        (StatusCode::NOT_FOUND, "not_found")
    );
    let (status, _) = api
        .call(
            &api.owner(),
            Method::PATCH,
            &format!("/accounts/{}/close-settings", Uuid::now_v7()),
            Some(body),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(api.rows("account_close_settings").await, 0);
    assert!(
        api.audits("finance.account_close_settings.update")
            .await
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn the_settings_route_refuses_a_closed_account_and_a_bad_body(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    let (status, closed) = api.close_month(&api.owner(), JUNE, Some(0)).await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");

    let (status, locked) = api
        .settings(
            &api.owner(),
            json!({"first_close_month": "2026-05", "version": 1}),
        )
        .await;

    assert_eq!(
        (status, code(&locked)),
        (StatusCode::UNPROCESSABLE_ENTITY, "close_settings_locked")
    );
    assert_eq!(
        locked["error"]["message"],
        "Não dá para mudar com meses fechados. Reabra a conta antes."
    );
    for body in [
        json!({"first_close_month": "2026-05"}),
        json!({"version": 1, "unknown": true}),
        json!({"version": "1"}),
    ] {
        let (status, _) = api.settings(&api.owner(), body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    for body in [
        json!({"statement_mode": "sometimes", "version": 1}),
        json!({"first_close_month": "2026-13", "version": 1}),
        json!({"first_close_month": "junho", "version": 1}),
    ] {
        let (status, answer) = api.settings(&api.owner(), body).await;
        assert_eq!(
            (status, code(&answer)),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            "{answer}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_close_route_answers_201_with_the_close_its_audit_and_its_event(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    api.transaction(CashDirection::In, 10_000, "2026-06-10")
        .await;

    let (status, body) = api.close_month(&api.owner(), JUNE, Some(10_000)).await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    let data = &body["data"];
    assert_eq!(data["account_id"], json!(api.account.id()));
    assert_eq!(data["month"], JUNE);
    assert_eq!(data["system_balance_cents"], 10_000);
    assert_eq!(data["compared_balance_cents"], 10_000);
    assert_eq!(data["compared_source"], "counted");
    assert_eq!(data["month_closed"], true);
    assert!(data["closed_at"].is_string());
    assert_eq!(api.live_closes().await, 1);
    let audits = api.audits("finance.account_period.close").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["payload"]["entity_id"], data["id"]);
    let events = api.outbox("AccountPeriodClosed").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["payload"]["month"], "2026-06-01");
    assert_eq!(events[0]["payload"]["close_id"], data["id"]);
    assert_eq!(api.rows("month_closes").await, 1);
    assert_eq!(api.audits("finance.month_period.close").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_close_route_answers_the_refusals_with_status_code_and_text(pool: PgPool) {
    let api = Api::new(&pool).await;
    let owner = api.owner();
    let (status, body) = api.close_month(&owner, JUNE, None).await;
    assert_eq!(
        (status, code(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "first_close_month_missing"
        )
    );
    assert_eq!(
        body["error"]["message"],
        "Escolha o primeiro mês a fechar desta conta."
    );
    api.without_statement_from_june().await;

    let (status, body) = api.close_month(&owner, JUNE, Some(1)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "counted_balance_differs")
    );
    let (status, body) = api.close_month(&owner, JUNE, None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    let (status, body) = api.close_month(&owner, "2026-07", Some(0)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_close_order")
    );
    assert_eq!(body["error"]["message"], "Feche 06/2026 desta conta antes.");
    let (status, body) = api.close_month(&owner, "2026-05", Some(0)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_close_order")
    );
    let this_month = crate::enterprise::value_objects::calendar::today()
        .format("%Y-%m")
        .to_string();
    let (status, body) = api.close_month(&owner, &this_month, Some(0)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_not_ended")
    );
    assert_eq!(api.live_closes().await, 0);
    let (status, _) = api.close_month(&owner, JUNE, Some(0)).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, body) = api.close_month(&owner, JUNE, Some(0)).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "period_already_closed")
    );
    assert_eq!(
        body["error"]["message"],
        "Essa conta já estava fechada em 06/2026."
    );
    assert_eq!(api.live_closes().await, 1);
    assert_eq!(api.outbox("AccountPeriodClosed").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_close_route_refuses_a_counted_balance_on_an_account_with_statement(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (status, body) = api
        .settings(
            &api.owner(),
            json!({"first_close_month": JUNE, "version": 0}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (status, body) = api.close_month(&api.owner(), JUNE, Some(0)).await;

    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "invalid")
    );
    assert_eq!(
        body["error"]["message"],
        "O saldo contado só vale para contas sem extrato."
    );
    let (status, body) = api.close_month(&api.owner(), JUNE, None).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "period_not_reconciled")
    );
    assert_eq!(api.live_closes().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_close_route_is_owner_only_hides_other_companies_and_checks_the_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;

    for actor in not_owners(&api) {
        let (status, body) = api.close_month(&actor, JUNE, Some(0)).await;
        assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, "forbidden"));
    }
    let (status, body) = api.close_month(&owner(Uuid::now_v7()), JUNE, Some(0)).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    for month in ["2026-6", "2026-06-01", "junho", "2026-13"] {
        let (status, _) = api.close_month(&api.owner(), month, Some(0)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{month}");
    }
    let (status, _) = api
        .call(
            &api.owner(),
            Method::POST,
            &api.path("/period-closes"),
            Some(json!({"month": JUNE, "other": 1})),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(api.live_closes().await, 0);
    assert!(api.outbox("AccountPeriodClosed").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_reopen_route_answers_the_months_and_records_the_reason_as_personal(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    for month in [JUNE, "2026-07", "2026-08"] {
        assert_eq!(
            api.close_month(&api.owner(), month, Some(0)).await.0,
            StatusCode::CREATED
        );
    }
    let owner = api.owner();

    let (status, body) = api.reopen_month(&owner, "2026-07", REASON).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["data"],
        json!({"account_months": ["2026-07", "2026-08"], "company_months": ["2026-07", "2026-08"]})
    );
    assert_eq!(api.live_closes().await, 1);
    let causes: Vec<(String, String)> = sqlx::query_as(
        "SELECT to_char(month, 'YYYY-MM'), reopen_cause FROM finance.account_period_closes
         WHERE account_id = $1 AND reopened_at IS NOT NULL ORDER BY month",
    )
    .bind(api.account.id())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        causes,
        [
            ("2026-07".to_string(), "account".to_string()),
            ("2026-08".to_string(), "earlier_account".to_string()),
        ]
    );
    let month_causes: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT to_char(month, 'YYYY-MM'), reopen_cause FROM finance.month_closes
         WHERE company_id = $1 ORDER BY month",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        month_causes,
        [
            ("2026-06".to_string(), None),
            ("2026-07".to_string(), Some("account_reopen".to_string())),
            ("2026-08".to_string(), Some("account_reopen".to_string())),
        ]
    );
    let audits = api.audits("finance.account_period.reopen").await;
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["payload"]["personal_fields"], json!(["/reason"]));
    assert_eq!(audits[0]["payload"]["after"]["reason"], REASON);
    assert_eq!(
        audits[0]["payload"]["after"]["months"],
        json!(["2026-07", "2026-08"])
    );
    let month_audits = api.audits("finance.month_period.reopen").await;
    assert_eq!(month_audits.len(), 2);
    assert_eq!(
        month_audits[0]["payload"]["personal_fields"],
        json!(["/reason"])
    );
    assert_eq!(
        month_audits[0]["payload"]["after"]["cause"],
        "account_reopen"
    );
    let events = api.outbox("AccountPeriodReopened").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["payload"]["reason"], REASON);
    assert_eq!(
        events[0]["payload"]["months"],
        json!(["2026-07-01", "2026-08-01"])
    );
    assert_eq!(
        events[0]["payload"]["company_months"],
        json!(["2026-07-01", "2026-08-01"])
    );
    assert_eq!(events[0]["payload"]["account_name"], "Sicredi");
}

#[sqlx::test(migrations = false)]
async fn the_reopen_route_refuses_a_repeat_a_bad_reason_and_a_bad_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    assert_eq!(
        api.close_month(&api.owner(), JUNE, Some(0)).await.0,
        StatusCode::CREATED
    );
    let owner = api.owner();

    for reason in [
        "curto",
        "",
        "          ",
        &"x".repeat(5_001),
        "linha um\nlinha dois",
    ] {
        let (status, body) = api.reopen_month(&owner, JUNE, reason).await;
        assert_eq!(
            (status, code(&body)),
            (StatusCode::UNPROCESSABLE_ENTITY, "invalid"),
            "{reason:?}"
        );
    }
    assert_eq!(api.live_closes().await, 1);
    let (status, body) = api.reopen_month(&owner, "2026-07", REASON).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "period_not_closed")
    );
    for month in ["2026-6", "junho", "2026-00"] {
        let (status, _) = api.reopen_month(&owner, month, REASON).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{month}");
    }
    assert_eq!(
        api.reopen_month(&owner, JUNE, REASON).await.0,
        StatusCode::OK
    );
    let (status, body) = api.reopen_month(&owner, JUNE, REASON).await;
    assert_eq!(
        (status, code(&body)),
        (StatusCode::CONFLICT, "period_not_closed")
    );
    assert_eq!(
        body["error"]["message"],
        "Essa conta já tinha sido reaberta."
    );
    assert_eq!(api.outbox("AccountPeriodReopened").await.len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_reopen_route_is_owner_only_and_hides_other_companies(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    assert_eq!(
        api.close_month(&api.owner(), JUNE, Some(0)).await.0,
        StatusCode::CREATED
    );

    for actor in not_owners(&api) {
        let (status, body) = api.reopen_month(&actor, JUNE, REASON).await;
        assert_eq!((status, code(&body)), (StatusCode::FORBIDDEN, "forbidden"));
    }
    let (status, body) = api.reopen_month(&owner(Uuid::now_v7()), JUNE, REASON).await;
    assert_eq!((status, code(&body)), (StatusCode::NOT_FOUND, "not_found"));
    assert_eq!(api.live_closes().await, 1);
    assert!(api.outbox("AccountPeriodReopened").await.is_empty());
}

#[test]
fn the_openapi_lists_the_close_settings_close_and_reopen_routes_with_their_statuses() {
    let spec = serde_json::to_value(StatementsApiDoc::openapi()).unwrap();
    let expect = [
        (
            "/accounts/{id}/close-settings",
            "patch",
            vec!["200", "400", "401", "403", "404", "409", "422", "500"],
        ),
        (
            "/accounts/{id}/period-closes",
            "post",
            vec![
                "201", "400", "401", "403", "404", "409", "422", "500", "503",
            ],
        ),
        (
            "/accounts/{id}/period-closes/{month}/reopen",
            "post",
            vec!["200", "400", "401", "403", "404", "409", "422", "500"],
        ),
    ];
    for (path, method, statuses) in expect {
        let responses = &spec["paths"][path][method]["responses"];
        assert!(responses.is_object(), "{method} {path}");
        for status in statuses {
            assert!(responses[status].is_object(), "{method} {path} {status}");
        }
    }
}

const JULY: &str = "2026-07";

fn absent(body: &Value, keys: &[&str]) {
    for key in keys {
        assert!(body["error"][key].is_null(), "{key} in {body}");
    }
}

impl Api {
    async fn first_close_from_july(&self) {
        let (status, body) = self
            .settings(
                &self.owner(),
                json!({"first_close_month": JULY, "version": 0}),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
}

#[sqlx::test(migrations = false)]
async fn period_not_reconciled_carries_the_differences_and_the_balance_gap(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.first_close_from_july().await;
    let (status, _) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = api.close_month(&api.owner(), JULY, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "period_not_reconciled");
    assert_eq!(body["error"]["message"], "Ainda há 1 diferença.");
    assert_eq!(body["error"]["differences"], json!(1));
    assert_eq!(body["error"]["difference_cents"], json!(43_700));
    absent(&body, &["month", "scope", "account_id"]);
    assert_eq!(api.live_closes().await, 0);
}

#[sqlx::test(migrations = false)]
async fn period_not_reconciled_with_everything_matched_carries_zero_differences_and_the_gap(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.first_close_from_july().await;
    api.transaction(CashDirection::Out, 4_700, "2026-07-27")
        .await;
    let (status, _) = api.upload(&api.owner(), &ofx()).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, body) = api.close_month(&api.owner(), JULY, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "period_not_reconciled");
    assert_eq!(
        body["error"]["message"],
        "O saldo do sistema difere do extrato em R$ 484,00."
    );
    assert_eq!(body["error"]["differences"], json!(0));
    assert_eq!(body["error"]["difference_cents"], json!(48_400));
    absent(&body, &["month"]);
}

#[sqlx::test(migrations = false)]
async fn period_not_reconciled_without_statement_or_balance_carries_neither_field(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.first_close_from_july().await;

    let (status, missing) = api.close_month(&api.owner(), JULY, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{missing}");
    assert_eq!(code(&missing), "period_not_reconciled");
    assert_eq!(
        missing["error"]["message"],
        "Envie o extrato para conciliar."
    );
    absent(
        &missing,
        &["differences", "difference_cents", "month", "scope"],
    );

    let (status, _) = api.upload(&api.owner(), &ofx_without_ledger()).await;
    assert_eq!(status, StatusCode::CREATED);

    let (status, no_balance) = api.close_month(&api.owner(), JULY, None).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{no_balance}");
    assert_eq!(code(&no_balance), "period_not_reconciled");
    assert_eq!(
        no_balance["error"]["message"],
        "Informe o saldo do extrato."
    );
    absent(
        &no_balance,
        &["differences", "difference_cents", "month", "scope"],
    );
}

#[sqlx::test(migrations = false)]
async fn period_close_order_names_the_month_to_close_first_and_omits_it_before_the_first_month(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;

    let (status, later) = api.close_month(&api.owner(), "2026-08", Some(0)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{later}");
    assert_eq!(code(&later), "period_close_order");
    assert_eq!(
        later["error"]["message"],
        "Feche 06/2026 desta conta antes."
    );
    assert_eq!(later["error"]["month"], "2026-06");
    absent(&later, &["differences", "difference_cents", "scope"]);

    let (status, earlier) = api.close_month(&api.owner(), "2026-05", Some(0)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{earlier}");
    assert_eq!(code(&earlier), "period_close_order");
    absent(&earlier, &["month", "differences", "difference_cents"]);
}

#[sqlx::test(migrations = false)]
async fn counted_balance_differs_carries_no_structured_field(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;

    let (status, body) = api.close_month(&api.owner(), JUNE, Some(1)).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "counted_balance_differs");
    absent(
        &body,
        &[
            "month",
            "differences",
            "difference_cents",
            "scope",
            "account_id",
        ],
    );
}

#[sqlx::test(migrations = false)]
async fn statement_incomplete_period_names_the_month_of_the_upload(pool: PgPool) {
    let api = Api::new(&pool).await;
    let short = String::from_utf8(ofx())
        .unwrap()
        .replace("<DTEND>20260731000000", "<DTEND>20260730000000")
        .into_bytes();

    let (status, body) = api.upload(&api.owner(), &short).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "statement_incomplete_period");
    assert_eq!(body["error"]["month"], "2026-07");
    absent(&body, &["differences", "difference_cents", "scope"]);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_refuses_the_statement_routes_with_the_account_scope_and_its_month(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.close("2026-07-01").await;

    let (status, body) = api.upload(&api.owner(), &ofx()).await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "period_closed");
    assert_eq!(body["error"]["scope"], "account");
    assert_eq!(body["error"]["month"], "2026-07");
    assert_eq!(body["error"]["account_id"], json!(api.account.id()));
    absent(&body, &["differences", "difference_cents"]);
}

#[sqlx::test(migrations = false)]
async fn the_months_list_answers_the_contract_fields_and_checks_the_year(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.close(JULY_FIRST).await;

    let (status, body) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months?year=2026",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let july = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["month"] == "2026-07")
        .unwrap()
        .clone();
    assert_eq!(
        july,
        json!({
            "month": "2026-07",
            "state": "open",
            "changed_after_close": false,
            "required_accounts": 1,
            "closed_accounts": 1,
        })
    );
    let (status, _) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months?year=dois",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months?year=1999",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["field"], "year");
    let (status, _) = api
        .call(
            &api.key(&["account:read"]),
            Method::GET,
            "/period-closes/months?year=2026",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .call(
            &api.member(&[UPLOAD, RECONCILE]),
            Method::GET,
            "/period-closes/months?year=2026",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[sqlx::test(migrations = false)]
async fn the_month_detail_answers_the_contract_fields_and_its_statuses(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.close(JULY_FIRST).await;

    let (status, body) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months/2026-07",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let data = &body["data"];
    assert_eq!(data["month"], "2026-07");
    assert_eq!(data["state"], "open");
    assert_eq!(data["changed_after_close"], false);
    assert!(data["closed_at"].is_null() && data["closed_by_name"].is_null());
    assert_eq!(data["locks"], json!({"stock": true}));
    assert_eq!(data["marks"], json!([]));
    assert_eq!(data["owner_count"], 1);
    let account = &data["accounts"][0];
    assert_eq!(
        account["account"],
        json!({"id": api.account.id(), "name": "Sicredi", "kind": "bank", "removed": false})
    );
    assert_eq!(account["state"], "closed");
    assert_eq!(account["statement_mode"], "with_statement");
    assert_eq!(account["required"], true);
    assert_eq!(account["last_closed_month"], "2026-07");
    assert_eq!(account["close_settings_version"], 0);
    assert!(account["first_close_month"].is_null() && account["statement"].is_null());
    assert_eq!(account["balances"]["as_of"], "2026-07-31");
    assert!(account["close"]["id"].is_string());
    assert_eq!(account["can_close"]["reason"], "period_already_closed");
    assert_eq!(
        account["reopen_preview"],
        json!({"account_months": ["2026-07"], "company_months": []})
    );
    assert_eq!(data["history"][0]["kind"], "account_closed");
    assert!(data["history"][0]["invoice_number"].is_null());

    let (status, _) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months/2026-13",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = api
        .call(
            &api.owner(),
            Method::GET,
            "/period-closes/months/2100-01",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for month in ["1999-12", "2101-01"] {
        let (status, body) = api
            .call(
                &api.owner(),
                Method::GET,
                &format!("/period-closes/months/{month}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(body["error"]["field"], "month");
    }
    let (status, _) = api
        .call(
            &api.member(&["transaction:read"]),
            Method::GET,
            "/period-closes/months/2026-07",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

const JULY_FIRST: &str = "2026-07-01";

#[test]
fn the_openapi_lists_the_month_routes_with_their_statuses() {
    let spec = serde_json::to_value(StatementsApiDoc::openapi()).unwrap();
    let expect = [
        (
            "/period-closes/months",
            "get",
            vec!["200", "400", "401", "403", "422", "500"],
        ),
        (
            "/period-closes/months/{month}",
            "get",
            vec!["200", "400", "401", "403", "404", "422", "500", "503"],
        ),
    ];
    for (path, method, statuses) in expect {
        let responses = &spec["paths"][path][method]["responses"];
        assert!(responses.is_object(), "{method} {path}");
        for status in statuses {
            assert!(responses[status].is_object(), "{method} {path} {status}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_and_reabrir_mes_answer_the_month_detail_and_their_refusals(pool: PgPool) {
    let api = Api::new(&pool).await;
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'with_statement', '2026-07-01', 1, gen_random_uuid(), now())",
    )
    .bind(api.account.id())
    .bind(api.company_id)
    .execute(&pool)
    .await
    .unwrap();
    let close = "/period-closes/months/2026-07/close";
    let reopen = "/period-closes/months/2026-07/reopen";

    let (status, body) = api.call(&api.owner(), Method::POST, close, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "month_accounts_open");
    assert_eq!(
        body["error"]["message"],
        "Ainda há contas abertas neste mês: Sicredi."
    );
    assert_eq!(
        body["error"]["open_accounts"],
        json!([{ "id": api.account.id(), "name": "Sicredi" }])
    );

    api.close(JULY_FIRST).await;
    let (status, body) = api.call(&api.owner(), Method::POST, close, None).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "closed");
    let (status, body) = api.call(&api.owner(), Method::POST, close, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "period_already_closed");

    let (status, body) = api
        .call(
            &api.owner(),
            Method::POST,
            reopen,
            Some(json!({"reason": "curto"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid");
    let reason = json!({"reason": "Nota de julho chegou atrasada."});
    let (status, body) = api
        .call(&api.owner(), Method::POST, reopen, Some(reason.clone()))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "reopened");
    assert_eq!(body["data"]["accounts"][0]["state"], "closed");
    let (status, body) = api
        .call(&api.owner(), Method::POST, reopen, Some(reason.clone()))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "period_not_closed");

    for actor in [api.member(&["account:read"]), api.key(&["account:read"])] {
        let (status, _) = api.call(&actor, Method::POST, close, None).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = api
            .call(&actor, Method::POST, reopen, Some(reason.clone()))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-13/close",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[test]
fn the_openapi_lists_the_month_writes_with_their_statuses() {
    let spec = serde_json::to_value(StatementsApiDoc::openapi()).unwrap();
    for (path, statuses) in [
        (
            "/period-closes/months/{month}/close",
            vec!["200", "400", "401", "403", "409", "422", "500"],
        ),
        (
            "/period-closes/months/{month}/reopen",
            vec!["200", "400", "401", "403", "409", "422", "500"],
        ),
    ] {
        let responses = &spec["paths"][path]["post"]["responses"];
        assert!(responses.is_object(), "{path}");
        for status in statuses {
            assert!(responses[status].is_object(), "{path} {status}");
        }
    }
}

impl Api {
    async fn other_account(&self, name: &str, opening_on: &str) -> Uuid {
        let account = Account::new(
            self.company_id,
            name,
            AccountKind::Cash,
            None,
            0,
            date(opening_on),
        )
        .unwrap();
        let mut changes = Changes::audited(action(account.id()));
        changes.accounts.push(Stored::New(account.clone()));
        assert!(
            repositories(&self.pool)
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        account.id()
    }

    async fn remove_on(&self, account_id: Uuid, at: &str) {
        sqlx::query("UPDATE finance.accounts SET deleted_at = $2::timestamptz WHERE id = $1")
            .bind(account_id)
            .bind(at)
            .execute(&self.pool)
            .await
            .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_answers_not_ended_for_the_current_and_a_later_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    let this_month = crate::enterprise::value_objects::calendar::today()
        .format("%Y-%m")
        .to_string();

    let (status, body) = api
        .call(
            &api.owner(),
            Method::POST,
            &format!("/period-closes/months/{this_month}/close"),
            None,
        )
        .await;
    let (later_status, later) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2099-01/close",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "period_not_ended");
    assert_eq!(later_status, StatusCode::UNPROCESSABLE_ENTITY, "{later}");
    assert_eq!(code(&later), "period_not_ended");
    assert_eq!(api.rows("month_closes").await, 0);
    assert_eq!(api.audits("finance.month_period.close").await.len(), 0);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_of_a_company_without_accounts_is_refused_422_writing_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let empty = owner(Uuid::now_v7());

    let (status, body) = api
        .call(
            &empty,
            Method::POST,
            "/period-closes/months/2026-07/close",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "invalid");
    assert_eq!(body["error"]["field"], "month");
    let (status, _) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-07/reopen",
            Some(json!({"reason": REASON})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(api.rows("month_closes").await, 0);
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.month_closes")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_with_accounts_but_none_required_that_month_still_closes(pool: PgPool) {
    let api = Api::new(&pool).await;
    let company = Uuid::now_v7();
    let future = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Futura', 'cash', 0, DATE '2026-09-01', now())",
    )
    .bind(future)
    .bind(company)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'without_statement', '2026-05-01', 1, gen_random_uuid(), now())",
    )
    .bind(future)
    .bind(company)
    .execute(&pool)
    .await
    .unwrap();

    let (status, body) = api
        .call(
            &owner(company),
            Method::POST,
            "/period-closes/months/2026-05/close",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["data"]["state"], "closed");
    assert_eq!(body["data"]["accounts"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_settings_first_month_is_bounded_to_2000_through_2100(pool: PgPool) {
    let api = Api::new(&pool).await;

    for month in ["1999-12", "2101-01", "0001-01"] {
        let (status, body) = api
            .settings(
                &api.owner(),
                json!({"first_close_month": month, "version": 0}),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{month} {body}");
        assert_eq!(code(&body), "invalid");
        assert_eq!(body["error"]["field"], "first_close_month");
    }
    let stored: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.account_close_settings")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, 0);
    let (status, body) = api
        .settings(
            &api.owner(),
            json!({"first_close_month": "2000-01", "version": 0}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[sqlx::test(migrations = false)]
async fn the_account_close_month_is_bounded_to_2000_through_2100(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;

    for month in ["1999-12", "2101-01", "0001-01"] {
        let (status, body) = api.close_month(&api.owner(), month, Some(0)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{month} {body}");
        assert_eq!(code(&body), "invalid");
        assert_eq!(body["error"]["field"], "month");
    }
    assert_eq!(api.live_closes().await, 0);
    assert_eq!(api.audits("finance.account_period.close").await.len(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_is_not_found_for_close_or_reopen_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.without_statement_from_june().await;
    let old = api.other_account("Caixa antigo", "2026-01-01").await;
    sqlx::query(
        "INSERT INTO finance.account_close_settings
           (account_id, company_id, statement_mode, first_close_month, version, updated_by,
            updated_at)
         VALUES ($1, $2, 'without_statement', '2026-06-01', 1, gen_random_uuid(), now())",
    )
    .bind(old)
    .bind(api.company_id)
    .execute(&pool)
    .await
    .unwrap();
    api.remove_on(old, "2026-07-10T12:00:00Z").await;
    let path = |tail: &str| format!("/accounts/{old}{tail}");

    let (closed, body) = api
        .call(
            &api.owner(),
            Method::POST,
            &path("/period-closes"),
            Some(json!({"month": "2026-06", "counted_balance_cents": 0})),
        )
        .await;
    assert_eq!(closed, StatusCode::NOT_FOUND, "{body}");
    let (reopened, body) = api
        .call(
            &api.owner(),
            Method::POST,
            &path("/period-closes/2026-06/reopen"),
            Some(json!({"reason": REASON})),
        )
        .await;
    assert_eq!(reopened, StatusCode::NOT_FOUND, "{body}");
    assert!(api.audits("finance.account_period.close").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_month_writes_answer_422_for_a_month_outside_2000_to_2100(pool: PgPool) {
    let api = Api::new(&pool).await;

    for month in ["1999-12", "2101-01", "0001-01"] {
        let (status, closed) = api
            .call(
                &api.owner(),
                Method::POST,
                &format!("/period-closes/months/{month}/close"),
                None,
            )
            .await;
        let (reopen_status, reopened) = api
            .call(
                &api.owner(),
                Method::POST,
                &format!("/period-closes/months/{month}/reopen"),
                Some(json!({"reason": REASON})),
            )
            .await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{month} {closed}");
        assert_eq!(code(&closed), "invalid");
        assert_eq!(closed["error"]["field"], "month");
        assert_eq!(
            reopen_status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{month} {reopened}"
        );
        assert_eq!(code(&reopened), "invalid");
        assert_eq!(reopened["error"]["field"], "month");
    }
    assert_eq!(api.rows("month_closes").await, 0);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_refuses_a_month_before_the_oldest_closable_month_writing_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.first_close_from_july().await;

    let (status, before) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-06/close",
            None,
        )
        .await;
    let (open_status, open) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-07/close",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{before}");
    assert_eq!(code(&before), "invalid");
    assert_eq!(before["error"]["field"], "month");
    assert_eq!(
        before["error"]["message"],
        "Este mês é anterior ao primeiro mês de fechamento das contas."
    );
    assert_eq!(open_status, StatusCode::UNPROCESSABLE_ENTITY, "{open}");
    assert_eq!(code(&open), "month_accounts_open");
    assert_eq!(api.rows("month_closes").await, 0);
    assert_eq!(api.audits("finance.month_period.close").await.len(), 0);
}

#[test]
fn the_month_writes_document_data_as_nullable_and_required_and_the_422() {
    let spec = serde_json::to_value(StatementsApiDoc::openapi()).unwrap();
    let data = &spec["components"]["schemas"]["MonthWriteBody"];

    assert!(
        data["required"]
            .as_array()
            .unwrap()
            .contains(&json!("data")),
        "{data}"
    );
    let kinds = serde_json::to_string(&data["properties"]["data"]).unwrap();
    assert!(kinds.contains("null"), "{kinds}");
    for path in [
        "/period-closes/months/{month}/close",
        "/period-closes/months/{month}/reopen",
    ] {
        let ok = &spec["paths"][path]["post"]["responses"]["200"]["content"]["application/json"]["schema"]
            ["$ref"];
        assert_eq!(ok, "#/components/schemas/MonthWriteBody", "{path}");
        assert!(spec["paths"][path]["post"]["responses"]["422"].is_object());
    }
}

impl Api {
    async fn first_month(&self, account_id: Uuid, month: &str) {
        sqlx::query(
            "INSERT INTO finance.account_close_settings
               (account_id, company_id, statement_mode, first_close_month, version, updated_by,
                updated_at)
             VALUES ($1, $2, 'with_statement', $3, 1, gen_random_uuid(), now())",
        )
        .bind(account_id)
        .bind(self.company_id)
        .bind(date(month))
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn months_of(&self, actor: &Actor, year: i32) -> Vec<Value> {
        let (status, body) = self
            .call(
                actor,
                Method::GET,
                &format!("/period-closes/months?year={year}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].as_array().unwrap().clone()
    }

    async fn month_page(&self, actor: &Actor, month: &str) -> Value {
        let (status, body) = self
            .call(
                actor,
                Method::GET,
                &format!("/period-closes/months/{month}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn listed_names(&self, month: &str) -> Vec<(String, bool, bool)> {
        self.month_page(&self.owner(), month).await["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    row["account"]["name"].as_str().unwrap().to_string(),
                    row["required"].as_bool().unwrap(),
                    row["account"]["removed"].as_bool().unwrap(),
                )
            })
            .collect()
    }
}

fn month_row<'a>(rows: &'a [Value], month: &str) -> &'a Value {
    rows.iter().find(|row| row["month"] == month).unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_company_without_accounts_reads_an_empty_year_and_an_empty_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    let empty = owner(Uuid::now_v7());

    assert!(api.months_of(&empty, 2026).await.is_empty());
    assert!(api.months_of(&empty, 2005).await.is_empty());
    let page = api.month_page(&empty, "2026-07").await;
    assert_eq!(page["accounts"], json!([]));
    assert_eq!(page["state"], "open");
    assert_eq!(page["history"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn a_year_outside_the_accounts_span_lists_no_month(pool: PgPool) {
    let api = Api::new(&pool).await;

    assert!(api.months_of(&api.owner(), 2025).await.is_empty());
    assert!(api.months_of(&api.owner(), 2099).await.is_empty());
    let rows = api.months_of(&api.owner(), 2026).await;
    assert_eq!(rows.last().unwrap()["month"], "2026-01");
    assert!(rows.len() <= 12);
    assert!(rows.iter().all(|row| row["state"] == "open"));
}

#[sqlx::test(migrations = false)]
async fn the_months_never_start_at_a_removed_account_s_first_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.first_month(api.account.id(), "2026-05-01").await;
    let old = api.other_account("Caixa antigo", "2026-01-01").await;
    api.first_month(old, "2026-03-01").await;
    api.remove_on(old, "2026-04-10T12:00:00Z").await;

    let rows = api.months_of(&api.owner(), 2026).await;

    assert_eq!(rows.last().unwrap()["month"], "2026-05");
    assert_eq!(month_row(&rows, "2026-05")["required_accounts"], 1);
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_with_movement_is_never_listed_counted_or_named_by_fechar_mes(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let old = api.other_account("Caixa antigo", "2026-01-01").await;
    let category = Category::new(api.company_id, "Luz", CategoryKind::Expense).unwrap();
    let moved = Transaction::new(TransactionDraft {
        company_id: api.company_id,
        account_id: old,
        direction: CashDirection::Out,
        amount: 700,
        occurred_on: date("2026-08-05"),
        description: "Luz",
        origin: TransactionOrigin::Manual(category.id()),
    })
    .unwrap();
    let mut changes = Changes::audited(action(moved.id()));
    changes.categories.push(Stored::New(category));
    changes.transactions.push(Stored::New(moved));
    assert!(
        repositories(&api.pool)
            .unit_of_work
            .commit(changes)
            .await
            .unwrap()
    );
    api.remove_on(old, "2026-07-10T12:00:00Z").await;

    for month in ["2026-06", "2026-07", "2026-08", "2026-09"] {
        assert_eq!(
            api.listed_names(month).await,
            [("Sicredi".to_string(), true, false)],
            "{month}"
        );
    }
    let rows = api.months_of(&api.owner(), 2026).await;
    for month in ["2026-06", "2026-07", "2026-08", "2026-09"] {
        assert_eq!(month_row(&rows, month)["required_accounts"], 1, "{month}");
    }
    let (status, body) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-08/close",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "month_accounts_open");
    assert_eq!(
        body["error"]["message"],
        "Ainda há contas abertas neste mês: Sicredi."
    );
    assert_eq!(
        body["error"]["open_accounts"],
        json!([{"id": api.account.id(), "name": "Sicredi"}])
    );
    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.transactions WHERE account_id = $1 AND deleted_at IS NULL",
    )
    .bind(old)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(kept, 1);
}

#[sqlx::test(migrations = false)]
async fn an_account_opened_mid_month_counts_from_its_opening_month(pool: PgPool) {
    let api = Api::new(&pool).await;
    api.other_account("Caixa do meio", "2026-09-15").await;
    api.other_account("Caixa do dia 31", "2026-08-31").await;
    api.other_account("Caixa de outubro", "2026-10-01").await;

    let rows = api.months_of(&api.owner(), 2026).await;

    assert_eq!(month_row(&rows, "2026-07")["required_accounts"], 1);
    assert_eq!(month_row(&rows, "2026-08")["required_accounts"], 2);
    assert_eq!(month_row(&rows, "2026-09")["required_accounts"], 3);
    assert_eq!(month_row(&rows, "2026-10")["required_accounts"], 4);
    let august: Vec<String> = api
        .listed_names("2026-08")
        .await
        .into_iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(august, ["Caixa do dia 31", "Sicredi"]);
}

#[sqlx::test(migrations = false)]
async fn with_no_month_close_written_every_month_is_open_and_the_read_says_the_month_is_not_closed(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.close("2026-07-01").await;

    let rows = api.months_of(&api.owner(), 2026).await;
    let page = api.month_page(&api.owner(), "2026-07").await;
    let (status, read) = api.read(&api.owner()).await;

    assert!(rows.iter().all(|row| row["state"] == "open"));
    assert_eq!(page["state"], "open");
    assert_eq!(
        page["accounts"][0]["reopen_preview"]["company_months"],
        json!([])
    );
    assert_eq!(status, StatusCode::OK, "{read}");
    let (status, closed_read) = api
        .call(
            &api.owner(),
            Method::GET,
            &api.path("/reconciliations/2026-07"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{closed_read}");
    assert_eq!(closed_read["data"]["close"]["month_closed"], false);
    assert_eq!(
        closed_read["data"]["reopen_preview"]["company_months"],
        json!([])
    );
}

#[sqlx::test(migrations = false)]
async fn a_live_month_close_of_the_last_account_reads_closed_and_flags_the_account_close(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES ($1, $2, $3, DATE '2026-07-01', gen_random_uuid(), now(), 0, 0, 'counted', 0)",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(api.account.id())
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, DATE '2026-07-01', gen_random_uuid(), now(), 'last_account'),
                ($3, $2, DATE '2026-08-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .bind(Uuid::now_v7())
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let rows = api.months_of(&api.owner(), 2026).await;
    let page = api.month_page(&api.owner(), "2026-07").await;
    let (status, read) = api
        .call(
            &api.owner(),
            Method::GET,
            &api.path("/reconciliations/2026-07"),
            None,
        )
        .await;

    assert_eq!(month_row(&rows, "2026-07")["state"], "closed");
    assert_eq!(month_row(&rows, "2026-08")["state"], "closed");
    assert_eq!(month_row(&rows, "2026-06")["state"], "open");
    assert_eq!(page["state"], "closed");
    assert!(page["closed_at"].is_string());
    let kinds: Vec<&str> = page["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["month_closed", "account_closed"]);
    assert_eq!(status, StatusCode::OK, "{read}");
    assert_eq!(read["data"]["close"]["month_closed"], true);
    assert_eq!(
        read["data"]["reopen_preview"]["company_months"],
        json!(["2026-07"])
    );
}

#[sqlx::test(migrations = false)]
async fn another_company_s_month_close_never_shows_in_this_company_s_reads(pool: PgPool) {
    let api = Api::new(&pool).await;
    let other_company = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES ($1, $2, DATE '2026-07-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(Uuid::now_v7())
    .bind(other_company)
    .execute(&pool)
    .await
    .unwrap();

    let rows = api.months_of(&api.owner(), 2026).await;
    let page = api.month_page(&api.owner(), "2026-07").await;
    let closed = crate::infra::database::month_close_repository::find_closed_months(
        &pool,
        api.company_id,
        &[date("2026-07-01")],
    )
    .await
    .unwrap();

    assert_eq!(month_row(&rows, "2026-07")["state"], "open");
    assert_eq!(page["state"], "open");
    assert_eq!(page["history"], json!([]));
    assert!(closed.is_empty());
}

#[sqlx::test(migrations = false)]
async fn another_company_s_account_never_shows_in_this_company_s_month_page(pool: PgPool) {
    let api = Api::new(&pool).await;
    let stranger = owner(Uuid::now_v7());

    let page = api.month_page(&stranger, "2026-07").await;

    assert_eq!(page["accounts"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn the_reasons_are_hidden_from_keys_and_the_assistant_over_http(pool: PgPool) {
    let api = Api::new(&pool).await;
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause, reopened_by, reopened_at,
            reopen_reason, reopen_cause)
         VALUES ($1, $2, DATE '2026-07-01', gen_random_uuid(), now() - interval '2 days',
                 'manual', gen_random_uuid(), now(), 'Nota de julho chegou depois',
                 'month_reopen')",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .execute(&pool)
    .await
    .unwrap();
    let assistant = api.owner().with_assistant_connection(Uuid::now_v7());

    let seen_by_owner = api.month_page(&api.owner(), "2026-07").await;
    let seen_by_key = api.month_page(&api.key(&["account:read"]), "2026-07").await;
    let seen_by_assistant = api.month_page(&assistant, "2026-07").await;

    assert_eq!(seen_by_owner["state"], "reopened");
    let reasons = |page: &Value| -> Vec<Value> {
        page["history"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["reason"].clone())
            .collect()
    };
    assert!(reasons(&seen_by_owner).contains(&json!("Nota de julho chegou depois")));
    assert!(reasons(&seen_by_key).iter().all(Value::is_null));
    assert!(reasons(&seen_by_assistant).iter().all(Value::is_null));
}

impl Api {
    async fn settings_of(&self, account_id: Uuid, mode: &str, first: &str) {
        sqlx::query(
            "INSERT INTO finance.account_close_settings
               (account_id, company_id, statement_mode, first_close_month, version, updated_by,
                updated_at)
             VALUES ($1, $2, $3, $4::date, 1, gen_random_uuid(), now())",
        )
        .bind(account_id)
        .bind(self.company_id)
        .bind(mode)
        .bind(first)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn close_of(&self, account_id: Uuid, month: &str) -> (StatusCode, Value) {
        self.call(
            &self.owner(),
            Method::POST,
            &format!("/accounts/{account_id}/period-closes"),
            Some(json!({"month": month, "counted_balance_cents": 0})),
        )
        .await
    }

    async fn page(&self, month: &str) -> Value {
        let (status, body) = self
            .call(
                &self.owner(),
                Method::GET,
                &format!("/period-closes/months/{month}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }
}

fn names_of(page: &Value) -> Vec<String> {
    page["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["account"]["name"].as_str().unwrap().to_string())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_removed_account_closed_before_its_removal_vanishes_from_the_reads_and_the_month_recloses(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.settings_of(api.account.id(), "without_statement", "2026-07-01")
        .await;
    let old = api.other_account("Antiga", "2026-01-01").await;
    api.settings_of(old, "without_statement", "2026-07-01")
        .await;
    let (status, first) = api.close_of(old, "2026-07").await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let (status, last) = api.close_of(api.account.id(), "2026-07").await;
    assert_eq!(status, StatusCode::CREATED, "{last}");
    assert_eq!(last["data"]["month_closed"], true);
    api.remove_on(old, "2026-08-02T12:00:00Z").await;

    let closed = api.page("2026-07").await;

    assert_eq!(closed["state"], "closed");
    assert_eq!(names_of(&closed), ["Sicredi"]);
    let history = serde_json::to_string(&closed["history"]).unwrap();
    assert!(!history.contains("Antiga"), "{history}");
    let kinds: Vec<&str> = closed["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds
            .iter()
            .filter(|kind| **kind == "account_closed")
            .count(),
        1
    );
    let rows = api.months_of(&api.owner(), 2026).await;
    assert_eq!(month_row(&rows, "2026-07")["required_accounts"], 1);
    assert_eq!(month_row(&rows, "2026-07")["closed_accounts"], 1);

    let (status, reopened) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-07/reopen",
            Some(json!({"reason": REASON})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reopened}");
    assert_eq!(reopened["data"]["state"], "reopened");
    assert_eq!(names_of(&reopened["data"]), ["Sicredi"]);
    let (status, again) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-07/close",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["state"], "closed");
    let stored: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.account_period_closes
         WHERE account_id = $1 AND reopened_at IS NULL",
    )
    .bind(old)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored, 1);
}

#[sqlx::test(migrations = false)]
async fn fechar_mes_names_only_live_open_accounts_when_a_removed_one_is_open_with_lines(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.settings_of(api.account.id(), "without_statement", "2026-07-01")
        .await;
    let live = api.other_account("Viva", "2026-01-01").await;
    api.settings_of(live, "without_statement", "2026-07-01")
        .await;
    let old = api.other_account("Removida", "2026-01-01").await;
    api.settings_of(old, "with_statement", "2026-07-01").await;
    sqlx::query(
        "INSERT INTO finance.bank_statement_files (id, company_id, content, sha256, size_bytes)
         VALUES ($1, $2, 'OFX', decode(repeat('07', 32), 'hex'), 3)",
    )
    .bind(Uuid::now_v7())
    .bind(api.company_id)
    .execute(&pool)
    .await
    .unwrap();
    api.remove_on(old, "2026-09-02T12:00:00Z").await;
    let (status, closed) = api.close_of(api.account.id(), "2026-07").await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");

    let (status, body) = api
        .call(
            &api.owner(),
            Method::POST,
            "/period-closes/months/2026-07/close",
            None,
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "month_accounts_open");
    assert_eq!(
        body["error"]["message"],
        "Ainda há contas abertas neste mês: Viva."
    );
    assert_eq!(
        body["error"]["open_accounts"],
        json!([{"id": live, "name": "Viva"}])
    );
    let (status, last) = api.close_of(live, "2026-07").await;
    assert_eq!(status, StatusCode::CREATED, "{last}");
    assert_eq!(last["data"]["month_closed"], true);
}

#[sqlx::test(migrations = false)]
async fn every_period_close_endpoint_answers_404_for_a_removed_account_and_writes_nothing(
    pool: PgPool,
) {
    let api = Api::new(&pool).await;
    api.settings_of(api.account.id(), "without_statement", "2026-07-01")
        .await;
    let old = api.other_account("Antiga", "2026-01-01").await;
    api.settings_of(old, "without_statement", "2026-07-01")
        .await;
    let (status, _) = api.close_of(old, "2026-07").await;
    assert_eq!(status, StatusCode::CREATED);
    api.remove_on(old, "2026-08-02T12:00:00Z").await;
    let before: (i64, i64) = (
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.account_period_closes WHERE reopened_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
    );
    let path = |tail: &str| format!("/accounts/{old}{tail}");

    let calls = [
        (
            Method::POST,
            path("/period-closes"),
            Some(json!({"month": "2026-08", "counted_balance_cents": 0})),
        ),
        (
            Method::POST,
            path("/period-closes/2026-07/reopen"),
            Some(json!({"reason": REASON})),
        ),
        (Method::GET, path("/reconciliations/2026-07"), None),
        (
            Method::PATCH,
            path("/close-settings"),
            Some(json!({"first_close_month": "2026-06", "version": 1})),
        ),
        (
            Method::PUT,
            path("/statements/2026-07/balance"),
            Some(json!({"balance_cents": 0, "version": 0})),
        ),
    ];
    for (method, uri, body) in calls {
        let (status, answer) = api.call(&api.owner(), method.clone(), &uri, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method} {uri} {answer}");
    }
    let upload = api
        .upload_to(&api.owner(), &path("/statements/2026-07"), &ofx())
        .await;
    assert_eq!(upload.0, StatusCode::NOT_FOUND, "{:?}", upload.1);

    let after: (i64, i64) = (
        sqlx::query_scalar(
            "SELECT count(*) FROM finance.account_period_closes WHERE reopened_at IS NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        sqlx::query_scalar(
            "SELECT count(*) FROM outbox.events WHERE event_type = 'ActionPerformed'",
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
    );
    assert_eq!(before, after);
}
