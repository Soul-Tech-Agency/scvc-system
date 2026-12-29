use std::sync::Arc;

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};
use shared_kernel::Actor;
use sqlx::PgPool;
use uuid::Uuid;

use super::sharing_router;
use super::title_retry_tests::{Http, owner_posts, permissions, read, user};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{inbox, system};
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;

const CREATE: &[&str] = &["settlement:create", "transaction:create"];
const READ: &[&str] = &[
    "settlement:create",
    "settlement:read",
    "transaction:create",
    "transaction:read",
];

struct Money {
    http: Http,
    owner: Actor,
    clerk: Uuid,
    account: Value,
    bank: Value,
    title: Value,
}

impl Money {
    async fn new(pool: &PgPool) -> Self {
        let http = Http::new(pool).await;
        let owner = http.kit.owner();
        let bank = owner_posts(&http, &owner, "/accounts", account("Sicredi")).await["id"].clone();
        let account = owner_posts(&http, &owner, "/accounts", account("Caixa")).await["id"].clone();
        let title = owner_posts(&http, &owner, "/titles", http.body()).await["id"].clone();
        Self {
            http,
            owner,
            clerk: Uuid::now_v7(),
            account,
            bank,
            title,
        }
    }

    fn clerk(&self, granted: &[&str]) -> Actor {
        user(self.clerk, self.http.kit.company_id, granted)
    }

    fn settlement(&self) -> Value {
        json!({
            "title_id": self.title,
            "version": 0,
            "installment_number": 1,
            "account_id": self.account,
            "amount": 20_000,
            "interest": 500,
            "settled_on": "2026-04-10"
        })
    }

    fn transaction(&self) -> Value {
        json!({
            "account_id": self.account,
            "direction": "out",
            "amount": 32_000,
            "occurred_on": "2026-04-10",
            "description": "Conta de luz",
            "category_id": self.http.kit.expense().id()
        })
    }

    fn transfer(&self) -> Value {
        json!({
            "to_account_id": self.bank,
            "amount": 50_000,
            "occurred_on": "2026-04-10",
            "description": "Depósito do caixa"
        })
    }

    fn transfer_uri(&self) -> String {
        transfer_from(&self.account)
    }

    fn requests(&self) -> [(String, Value); 3] {
        [
            ("/settlements".to_string(), self.settlement()),
            ("/transactions".to_string(), self.transaction()),
            (self.transfer_uri(), self.transfer()),
        ]
    }

    async fn post(&self, uri: &str, actor: &Actor, key: Uuid, body: Value) -> (StatusCode, Value) {
        read(
            self.http
                .send(Method::POST, uri, actor, Some(key), body)
                .await,
        )
        .await
    }

    async fn owner_calls(&self, method: Method, uri: &str, id: &Value, body: Value) {
        let uri = format!("{uri}/{}", id.as_str().unwrap());
        let (status, body) =
            read(self.http.send(method, &uri, &self.owner, None, body).await).await;
        assert!(status.is_success(), "{uri} {status} {body}");
    }

    async fn close_april(&self, company_id: Uuid, account: &Value) {
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES (gen_random_uuid(), $1, $2, '2026-04-01', gen_random_uuid(), now(), 0, 0,
                     'counted', 0)",
        )
        .bind(company_id)
        .bind(account.as_str().unwrap().parse::<Uuid>().unwrap())
        .execute(&self.http.pool)
        .await
        .unwrap();
    }

    /// Sends the same request twice, both waiting at the claim, and answers the one id.
    async fn pair(&self, uri: &str, actor: &Actor, body: Value) -> Value {
        let key = Uuid::now_v7();
        let held = self.http.hold_claims().await;
        let (first, second, ()) = tokio::join!(
            self.post(uri, actor, key, body.clone()),
            self.post(uri, actor, key, body),
            async {
                self.http.until_waiting(2).await;
                held.rollback().await.unwrap();
            }
        );
        let mut statuses = [first.0, second.0];
        statuses.sort();
        assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
        assert_eq!(id_of(&first.1), id_of(&second.1));
        id_of(&first.1)
    }

    /// Makes the first request fail after its claim, then sends it again. A transfer fails on its
    /// incoming side, the second one.
    async fn after_a_rollback(&self, uri: &str, actor: &Actor, body: Value) {
        let key = Uuid::now_v7();
        let before = (self.transactions().await, self.http.keys().await);
        sqlx::query(if uri.ends_with("/transfer") {
            "ALTER TABLE finance.transactions
             ADD CONSTRAINT refused CHECK (direction <> 'in') NOT VALID"
        } else {
            "ALTER TABLE finance.transactions ADD CONSTRAINT refused CHECK (false) NOT VALID"
        })
        .execute(&self.http.pool)
        .await
        .unwrap();
        let (failed, answer) = self.post(uri, actor, key, body.clone()).await;
        assert!(!failed.is_success(), "{uri} {answer}");
        assert_eq!(
            (self.transactions().await, self.http.keys().await),
            before,
            "{uri}"
        );
        sqlx::query("ALTER TABLE finance.transactions DROP CONSTRAINT refused")
            .execute(&self.http.pool)
            .await
            .unwrap();

        let (status, answer) = self.post(uri, actor, key, body).await;

        assert_eq!(status, StatusCode::CREATED, "{uri} {answer}");
        assert_eq!(self.http.keys().await, before.1 + 1);
    }

    /// Sends two bodies with one key, both waiting at the claim: one is saved.
    async fn two_bodies_at_once(&self, uri: &str, actor: &Actor, body: Value) {
        let (key, keys) = (Uuid::now_v7(), self.http.keys().await);
        let mut other = body.clone();
        other["amount"] = json!(1);
        let held = self.http.hold_claims().await;

        let (first, second, ()) = tokio::join!(
            self.post(uri, actor, key, body),
            self.post(uri, actor, key, other),
            async {
                self.http.until_waiting(2).await;
                held.rollback().await.unwrap();
            }
        );

        let (saved, refused) = if first.0 == StatusCode::CREATED {
            (first, second)
        } else {
            (second, first)
        };
        assert_eq!(saved.0, StatusCode::CREATED, "{uri} {}", saved.1);
        assert_eq!(code(&refused), "idempotency_key_reused", "{uri}");
        assert_eq!(self.http.keys().await, keys + 1);
    }

    async fn bank(&self, name: &str) -> Value {
        let mut body = account(name);
        body["kind"] = json!("bank");
        body["bank"] = json!({ "bank_code": "001", "branch": "0001", "number": "0000-0" });
        owner_posts(&self.http, &self.owner, "/accounts", body).await["id"].clone()
    }

    async fn debit_card(&self, name: &str, bank: &Value) -> Value {
        let body = json!({
            "kind": "debit", "name": name, "brand": "Bandeira Exemplo", "last_digits": "0042",
            "bank_account_id": bank
        });
        owner_posts(&self.http, &self.owner, "/cards", body).await["id"].clone()
    }

    fn paid_with(&self, bank: &Value, card: &Value) -> Value {
        let mut body = self.settlement();
        body["account_id"] = bank.clone();
        body["card_id"] = card.clone();
        body
    }

    async fn marks(&self) -> i64 {
        self.http
            .count("SELECT count(*) FROM finance.transaction_cards")
            .await
    }

    async fn settlements(&self) -> i64 {
        self.http
            .count("SELECT count(*) FROM finance.settlements")
            .await
    }

    async fn transactions(&self) -> i64 {
        self.http
            .count("SELECT count(*) FROM finance.transactions")
            .await
    }

    async fn settled(&self) -> i64 {
        self.http
            .count("SELECT sum(settled)::bigint FROM finance.installments")
            .await
    }
}

fn account(name: &str) -> Value {
    json!({ "name": name, "kind": "cash", "opening_balance": 1_000_000, "opening_on": "2026-01-01" })
}

fn transfer_from(account: &Value) -> String {
    format!("/accounts/{}/transfer", account.as_str().unwrap())
}

fn id_of(answer: &Value) -> Value {
    let data = &answer["data"];
    let id = data.get("transfer_id").unwrap_or(&data["id"]);
    assert!(id.is_string(), "{answer}");
    id.clone()
}

fn code(answer: &(StatusCode, Value)) -> &str {
    assert_eq!(answer.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", answer.1);
    answer.1["error"]["code"].as_str().unwrap()
}

#[sqlx::test(migrations = false)]
async fn two_equal_settlements_at_once_move_the_money_once(pool: PgPool) {
    let money = Money::new(&pool).await;
    let events = money.http.events().await;

    money
        .pair("/settlements", &money.clerk(CREATE), money.settlement())
        .await;

    assert_eq!(money.settlements().await, 1);
    assert_eq!(money.transactions().await, 1);
    assert_eq!(money.settled().await, 20_000);
    assert_eq!(money.http.events().await, events + 1);
}

#[sqlx::test(migrations = false)]
async fn two_equal_parts_with_two_keys_are_two_settlements(pool: PgPool) {
    let money = Money::new(&pool).await;
    let clerk = money.clerk(CREATE);
    let mut part = money.settlement();
    part["amount"] = json!(10_000);
    part.as_object_mut().unwrap().remove("version");
    let keys = [Uuid::now_v7(), Uuid::now_v7()];
    let mut saved = Vec::new();
    for key in keys {
        let (status, body) = money.post("/settlements", &clerk, key, part.clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        saved.push(body["data"]["id"].clone());
    }
    assert_ne!(saved[0], saved[1]);

    for (key, id) in keys.into_iter().zip(&saved) {
        let (status, body) = money.post("/settlements", &clerk, key, part.clone()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(&body["data"]["id"], id);
    }

    assert_eq!(
        (money.settlements().await, money.settled().await),
        (2, 20_000)
    );
}

#[sqlx::test(migrations = false)]
async fn a_second_equal_part_with_the_new_version_is_refused_under_the_key_of_the_first(
    pool: PgPool,
) {
    let money = Money::new(&pool).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    let mut first = money.settlement();
    first["amount"] = json!(10_000);
    let mut second = first.clone();
    second["version"] = json!(1);
    let (status, saved) = money.post("/settlements", &clerk, key, first.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");

    let refused = money
        .post("/settlements", &clerk, key, second.clone())
        .await;
    assert_eq!(code(&refused), "idempotency_key_reused");
    assert_eq!(
        refused.1["error"]["message"],
        "O registro anterior já foi salvo. Confira na lista antes de registrar outro."
    );
    assert_eq!(
        (money.settlements().await, money.settled().await),
        (1, 10_000)
    );

    let (status, again) = money.post("/settlements", &clerk, key, first).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again["data"]["id"], saved["data"]["id"]);

    let (status, other) = money
        .post("/settlements", &clerk, Uuid::now_v7(), second)
        .await;
    assert_eq!(status, StatusCode::CREATED, "{other}");
    assert_eq!(
        (money.settlements().await, money.settled().await),
        (2, 20_000)
    );
}

#[sqlx::test(migrations = false)]
async fn without_the_header_equal_requests_are_two_records(pool: PgPool) {
    let money = Money::new(&pool).await;
    let clerk = money.clerk(CREATE);
    let mut part = money.settlement();
    part["amount"] = json!(10_000);
    part.as_object_mut().unwrap().remove("version");

    let transfer_uri = money.transfer_uri();
    for (uri, body) in [
        ("/settlements", part),
        ("/transactions", money.transaction()),
        (transfer_uri.as_str(), money.transfer()),
    ] {
        for _ in 0..2 {
            let response = money
                .http
                .send(Method::POST, uri, &clerk, None, body.clone())
                .await;
            assert_eq!(response.status(), StatusCode::CREATED);
        }
    }

    assert_eq!(
        (money.settlements().await, money.transactions().await),
        (2, 8)
    );
    assert_eq!(money.http.keys().await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_settlement_reversed_since_is_refused(pool: PgPool) {
    let money = Money::new(&pool).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    let (_, saved) = money
        .post("/settlements", &clerk, key, money.settlement())
        .await;
    money
        .owner_calls(
            Method::DELETE,
            "/settlements",
            &saved["data"]["id"],
            json!({ "reason": "Pagamento lançado errado" }),
        )
        .await;

    let again = money
        .post("/settlements", &clerk, key, money.settlement())
        .await;

    assert_eq!(code(&again), "idempotency_record_removed");
    assert_eq!((money.settlements().await, money.settled().await), (1, 0));
}

#[sqlx::test(migrations = false)]
async fn a_key_repeated_after_the_month_closed_answers_the_saved_record(pool: PgPool) {
    let money = Money::new(&pool).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    let requests = [
        ("/settlements", money.settlement()),
        ("/transactions", money.transaction()),
    ];
    let keys = [key, Uuid::now_v7()];
    let mut saved = Vec::new();
    for ((uri, body), key) in requests.iter().zip(keys) {
        let (status, answer) = money.post(uri, &clerk, key, body.clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        saved.push(answer["data"]["id"].clone());
    }
    money
        .close_april(money.http.kit.company_id, &money.account)
        .await;

    for (((uri, body), key), id) in requests.iter().zip(keys).zip(&saved) {
        let (status, answer) = money.post(uri, &clerk, key, body.clone()).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert_eq!(&answer["data"]["id"], id);
    }
    let (_, refused) = money
        .post("/transactions", &clerk, Uuid::now_v7(), money.transaction())
        .await;
    assert_eq!(refused["error"]["code"], "period_closed");
    assert_eq!(money.transactions().await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_replay_of_a_corrected_settlement_shows_the_correction_only_to_who_reads(pool: PgPool) {
    let money = Money::new(&pool).await;
    let key = Uuid::now_v7();
    let (_, saved) = money
        .post(
            "/settlements",
            &money.clerk(CREATE),
            key,
            money.settlement(),
        )
        .await;
    money
        .owner_calls(
            Method::PATCH,
            "/settlements",
            &saved["data"]["id"],
            json!({ "amount": 15_000, "interest": 0 }),
        )
        .await;

    let (status, registered) = money
        .post(
            "/settlements",
            &money.clerk(CREATE),
            key,
            money.settlement(),
        )
        .await;
    let (_, current) = money
        .post("/settlements", &money.clerk(READ), key, money.settlement())
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(shown(&registered), shown(&saved));
    assert_eq!(current["data"]["amount"], 15_000);
    assert_eq!(current["data"]["net"], 15_000);
}

#[sqlx::test(migrations = false)]
async fn two_equal_payments_with_a_card_at_once_move_the_money_once(pool: PgPool) {
    let money = Money::new(&pool).await;
    let bank = money.bank("Banco Exemplo").await;
    let card = money.debit_card("Cartão Exemplo", &bank).await;

    money
        .pair(
            "/settlements",
            &money.clerk(CREATE),
            money.paid_with(&bank, &card),
        )
        .await;

    assert_eq!(
        (
            money.settlements().await,
            money.transactions().await,
            money.marks().await
        ),
        (1, 1, 1)
    );
}

#[sqlx::test(migrations = false)]
async fn a_payment_key_answers_after_its_card_changed_account_or_was_removed(pool: PgPool) {
    let money = Money::new(&pool).await;
    let bank = money.bank("Banco Exemplo").await;
    let other = money.bank("Outro banco").await;
    let card = money.debit_card("Cartão Exemplo", &bank).await;
    let key = Uuid::now_v7();
    let mut body = money.paid_with(&bank, &card);
    body["amount"] = json!(10_000);
    body.as_object_mut().unwrap().remove("version");
    let (status, saved) = money
        .post("/settlements", &money.clerk(CREATE), key, body.clone())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    assert_eq!(saved["data"]["card"]["id"], card);

    for (method, change, refusal) in [
        (
            Method::PATCH,
            json!({ "bank_account_id": other }),
            "card_account_changed",
        ),
        (Method::DELETE, Value::Null, "not_found"),
    ] {
        money.owner_calls(method, "/cards", &card, change).await;
        for granted in [CREATE, READ] {
            let (status, again) = money
                .post("/settlements", &money.clerk(granted), key, body.clone())
                .await;
            assert_eq!(status, StatusCode::OK, "{again}");
            assert_eq!(shown(&again), shown(&saved));
        }
        let (_, refused) = money
            .post(
                "/settlements",
                &money.clerk(CREATE),
                Uuid::now_v7(),
                body.clone(),
            )
            .await;
        assert_eq!(refused["error"]["code"], refusal);
    }

    assert_eq!((money.settlements().await, money.marks().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_payment_key_is_refused_with_another_card_or_without_it(pool: PgPool) {
    let money = Money::new(&pool).await;
    let bank = money.bank("Banco Exemplo").await;
    let card = money.debit_card("Cartão Exemplo", &bank).await;
    let other = money.debit_card("Outro cartão", &bank).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    let (status, saved) = money
        .post("/settlements", &clerk, key, money.paid_with(&bank, &card))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");

    let mut without = money.settlement();
    without["account_id"] = bank.clone();
    for body in [money.paid_with(&bank, &other), without] {
        let refused = money.post("/settlements", &clerk, key, body).await;
        assert_eq!(code(&refused), "idempotency_key_reused");
    }

    assert_eq!((money.settlements().await, money.marks().await), (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_replay_shows_the_corrected_card_only_to_who_reads(pool: PgPool) {
    let money = Money::new(&pool).await;
    let bank = money.bank("Banco Exemplo").await;
    let card = money.debit_card("Cartão Exemplo", &bank).await;
    let other = money.debit_card("Outro cartão", &bank).await;
    for (registered, corrected) in [
        (card.clone(), other),
        (card.clone(), Value::Null),
        (Value::Null, card),
    ] {
        let key = Uuid::now_v7();
        let mut body = money.paid_with(&bank, &registered);
        body["amount"] = json!(1_000);
        body.as_object_mut().unwrap().remove("version");
        let (status, saved) = money
            .post("/settlements", &money.clerk(CREATE), key, body.clone())
            .await;
        assert_eq!(status, StatusCode::CREATED, "{saved}");
        money
            .owner_calls(
                Method::PATCH,
                "/settlements",
                &saved["data"]["id"],
                json!({ "card_id": corrected }),
            )
            .await;

        let (_, clerk_sees) = money
            .post("/settlements", &money.clerk(CREATE), key, body.clone())
            .await;
        let (_, reader_sees) = money
            .post("/settlements", &money.clerk(READ), key, body)
            .await;

        assert_eq!(shown(&clerk_sees), shown(&saved));
        assert_eq!(reader_sees["data"]["card"]["id"], corrected);
    }
}

#[sqlx::test(migrations = false)]
async fn two_equal_transactions_at_once_move_the_money_once(pool: PgPool) {
    let money = Money::new(&pool).await;
    let events = money.http.events().await;

    money
        .pair("/transactions", &money.clerk(CREATE), money.transaction())
        .await;

    assert_eq!(money.transactions().await, 1);
    assert_eq!(money.http.events().await, events + 1);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_transaction_removed_since_is_refused(pool: PgPool) {
    let money = Money::new(&pool).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    let (_, saved) = money
        .post("/transactions", &clerk, key, money.transaction())
        .await;
    money
        .owner_calls(
            Method::DELETE,
            "/transactions",
            &saved["data"]["id"],
            Value::Null,
        )
        .await;

    let again = money
        .post("/transactions", &clerk, key, money.transaction())
        .await;

    assert_eq!(code(&again), "idempotency_record_removed");
    assert_eq!(money.transactions().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_replay_of_a_corrected_transaction_shows_the_correction_only_to_who_reads(pool: PgPool) {
    let money = Money::new(&pool).await;
    let key = Uuid::now_v7();
    let (_, saved) = money
        .post(
            "/transactions",
            &money.clerk(CREATE),
            key,
            money.transaction(),
        )
        .await;
    assert_eq!(saved["data"]["balance_after"], 968_000);
    money
        .owner_calls(
            Method::PATCH,
            "/transactions",
            &saved["data"]["id"],
            json!({ "version": 0, "amount": 40_000, "description": "Conta de luz e água" }),
        )
        .await;

    let (status, registered) = money
        .post(
            "/transactions",
            &money.clerk(CREATE),
            key,
            money.transaction(),
        )
        .await;
    let (_, current) = money
        .post(
            "/transactions",
            &money.clerk(READ),
            key,
            money.transaction(),
        )
        .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(registered["data"]["balance_after"], Value::Null);
    let mut expected = shown(&saved);
    expected["balance_after"] = Value::Null;
    assert_eq!(shown(&registered), expected);
    assert_eq!(current["data"]["amount"], 40_000);
    assert_eq!(current["data"]["description"], "Conta de luz e água");
    assert_eq!(current["data"]["balance_after"], 960_000);
}

#[sqlx::test(migrations = false)]
async fn a_saved_key_is_refused_with_another_body_and_without_the_permission(pool: PgPool) {
    let money = Money::new(&pool).await;
    for (uri, body) in money.requests() {
        let uri = uri.as_str();
        let key = Uuid::now_v7();
        money
            .post(uri, &money.clerk(CREATE), key, body.clone())
            .await;
        let mut other = body.clone();
        other["amount"] = json!(1);

        let reused = money.post(uri, &money.clerk(CREATE), key, other).await;
        let (status, answer) = money
            .post(
                uri,
                &money.clerk(&["settlement:read", "transaction:read"]),
                key,
                body,
            )
            .await;

        assert_eq!(code(&reused), "idempotency_key_reused");
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(answer.get("data").is_none());
    }
    assert_eq!(
        (money.settlements().await, money.transactions().await),
        (1, 4)
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_of_one_register_is_refused_in_another(pool: PgPool) {
    let money = Money::new(&pool).await;
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    money
        .post("/settlements", &clerk, key, money.settlement())
        .await;

    let reused = money
        .post("/transactions", &clerk, key, money.transaction())
        .await;

    assert_eq!(code(&reused), "idempotency_key_reused");
    assert_eq!(money.transactions().await, 1);
}

#[sqlx::test(migrations = false)]
async fn two_equal_transfers_at_once_write_both_sides_once(pool: PgPool) {
    let money = Money::new(&pool).await;
    let events = money.http.events().await;

    money
        .pair(
            &money.transfer_uri(),
            &money.clerk(CREATE),
            money.transfer(),
        )
        .await;

    assert_eq!(money.transactions().await, 2);
    assert_eq!(money.http.events().await, events + 1);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_transfer_is_refused_from_another_account(pool: PgPool) {
    let money = Money::new(&pool).await;
    let third =
        owner_posts(&money.http, &money.owner, "/accounts", account("Cofre")).await["id"].clone();
    let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
    money
        .post(&money.transfer_uri(), &clerk, key, money.transfer())
        .await;

    let reused = money
        .post(&transfer_from(&third), &clerk, key, money.transfer())
        .await;

    assert_eq!(code(&reused), "idempotency_key_reused");
    assert_eq!(money.transactions().await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_key_of_a_transfer_removed_since_by_either_side_is_refused(pool: PgPool) {
    let money = Money::new(&pool).await;
    let clerk = money.clerk(CREATE);

    for side in ["outgoing", "incoming"] {
        let key = Uuid::now_v7();
        let (_, saved) = money
            .post(&money.transfer_uri(), &clerk, key, money.transfer())
            .await;
        money
            .owner_calls(
                Method::DELETE,
                "/transactions",
                &saved["data"][side]["id"],
                Value::Null,
            )
            .await;

        let again = money
            .post(&money.transfer_uri(), &clerk, key, money.transfer())
            .await;

        assert_eq!(code(&again), "idempotency_record_removed");
    }
    assert_eq!(money.transactions().await, 4);
}

#[sqlx::test(migrations = false)]
async fn a_transfer_key_answers_after_the_month_closed_on_either_side(pool: PgPool) {
    for source_closed in [true, false] {
        let money = Money::new(&pool).await;
        let (clerk, key) = (money.clerk(CREATE), Uuid::now_v7());
        let uri = money.transfer_uri();
        let (_, saved) = money.post(&uri, &clerk, key, money.transfer()).await;
        let closed = if source_closed {
            &money.account
        } else {
            &money.bank
        };
        money.close_april(money.http.kit.company_id, closed).await;

        let (status, again) = money.post(&uri, &clerk, key, money.transfer()).await;
        let (_, refused) = money
            .post(&uri, &clerk, Uuid::now_v7(), money.transfer())
            .await;

        assert_eq!(status, StatusCode::OK, "{again}");
        assert_eq!(id_of(&again), id_of(&saved));
        assert_eq!(refused["error"]["code"], "period_closed");
    }
}

#[sqlx::test(migrations = false)]
async fn a_replay_of_a_corrected_transfer_shows_the_correction_only_to_who_reads(pool: PgPool) {
    let money = Money::new(&pool).await;
    let third =
        owner_posts(&money.http, &money.owner, "/accounts", account("Cofre")).await["id"].clone();
    let (uri, key) = (money.transfer_uri(), Uuid::now_v7());
    let (_, saved) = money
        .post(&uri, &money.clerk(CREATE), key, money.transfer())
        .await;
    money
        .owner_calls(
            Method::PATCH,
            "/transactions",
            &saved["data"]["outgoing"]["id"],
            json!({ "version": 0, "amount": 40_000, "to_account_id": third }),
        )
        .await;

    let (status, registered) = money
        .post(&uri, &money.clerk(CREATE), key, money.transfer())
        .await;
    let (_, current) = money
        .post(&uri, &money.clerk(READ), key, money.transfer())
        .await;

    assert_eq!(status, StatusCode::OK, "{registered}");
    for side in ["outgoing", "incoming"] {
        assert_eq!(
            shown(&json!({ "data": registered["data"][side] })),
            shown(&json!({ "data": saved["data"][side] }))
        );
        assert_eq!(current["data"][side]["amount"], 40_000);
    }
    assert_eq!(current["data"]["incoming"]["account_id"], third);
    assert_eq!(current["data"]["incoming"]["account_name"], "Cofre");
    assert_eq!(
        current["data"]["outgoing"]["counterpart_account_name"],
        "Cofre"
    );
}

#[sqlx::test(migrations = false)]
async fn a_transfer_replay_leaves_out_the_name_of_an_account_purged_since(pool: PgPool) {
    let money = Money::new(&pool).await;
    let third =
        owner_posts(&money.http, &money.owner, "/accounts", account("Cofre")).await["id"].clone();
    let (uri, key) = (money.transfer_uri(), Uuid::now_v7());
    let (_, saved) = money
        .post(&uri, &money.clerk(CREATE), key, money.transfer())
        .await;
    money
        .owner_calls(
            Method::PATCH,
            "/transactions",
            &saved["data"]["outgoing"]["id"],
            json!({ "version": 0, "to_account_id": third }),
        )
        .await;
    owner_posts(
        &money.http,
        &money.owner,
        &format!("/accounts/{}/purge", money.bank.as_str().unwrap()),
        Value::Null,
    )
    .await;

    let (status, again) = money
        .post(&uri, &money.clerk(CREATE), key, money.transfer())
        .await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(id_of(&again), id_of(&saved));
    assert_eq!(again["data"]["incoming"]["account_id"], money.bank);
    assert_eq!(again["data"]["incoming"]["account_name"], Value::Null);
    assert_eq!(again["data"]["outgoing"]["account_name"], "Caixa");
}

#[sqlx::test(migrations = false)]
async fn a_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let money = Money::new(&pool).await;

    for (uri, body) in money.requests() {
        money
            .after_a_rollback(&uri, &money.clerk(CREATE), body)
            .await;
    }

    assert_eq!(
        (money.settlements().await, money.transactions().await),
        (1, 4)
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_with_another_body_is_refused_while_the_first_is_in_flight(pool: PgPool) {
    let money = Money::new(&pool).await;

    for (uri, body) in money.requests() {
        money
            .two_bodies_at_once(&uri, &money.clerk(CREATE), body)
            .await;
    }

    assert_eq!(
        (money.settlements().await, money.transactions().await),
        (1, 4)
    );
}

#[sqlx::test(migrations = false)]
async fn the_same_key_of_another_user_company_or_integration_key_saves_its_own_record(
    pool: PgPool,
) {
    let (money, other) = (Money::new(&pool).await, Money::new(&pool).await);
    let caller = Uuid::now_v7();
    let company = money.http.kit.company_id;

    for route in 0..3 {
        let key = Uuid::now_v7();
        for (money, actor) in [
            (&money, user(caller, company, CREATE)),
            (&money, user(Uuid::now_v7(), company, CREATE)),
            (
                &money,
                Actor::integration(None, caller, company, permissions(CREATE)),
            ),
            (&other, user(caller, other.http.kit.company_id, CREATE)),
        ] {
            let (uri, mut body) = money.requests()[route].clone();
            body["amount"] = json!(5_000);
            body.as_object_mut().unwrap().remove("version");
            let (status, answer) = money.post(&uri, &actor, key, body).await;
            assert_eq!(status, StatusCode::CREATED, "{uri} {answer}");
        }
    }

    assert_eq!(
        (money.settlements().await, money.transactions().await),
        (4, 16)
    );
}

/// `created_at` comes back from the database with less precision.
fn shown(body: &Value) -> Value {
    let mut data = body["data"].clone();
    assert!(data.as_object_mut().unwrap().remove("created_at").is_some());
    data
}

struct Shared {
    money: Money,
    farm: Uuid,
    farm_owner: Actor,
    offer: String,
    card: Value,
}

const PAY: &str = "/intercompany-payments";
const PAYER: &[&str] = &["settlement:create", "shared_account:use"];

impl Shared {
    async fn new(pool: &PgPool) -> Self {
        let mut money = Money::new(pool).await;
        let company = money.http.kit.company_id;
        let farm = Uuid::now_v7();
        let owner = money.owner.user_id().unwrap();
        let owners = Arc::new(FakeOwnerDirectory::default());
        owners.company(company, "Cerealista Pioneiro");
        owners.company(farm, "Fazenda São Carlos");
        owners.own(company, owner);
        owners.own(farm, owner);
        money.http.router = money
            .http
            .router
            .clone()
            .merge(sharing_router(pool.clone(), owners));
        let farm_owner = Actor::user(None, owner, farm, true, Default::default());
        let card = owner_posts(
            &money.http,
            &farm_owner,
            "/accounts",
            account("Cartão SCVC"),
        )
        .await["id"]
            .clone();
        let link = owner_posts(
            &money.http,
            &money.owner,
            "/sharing-links",
            json!({ "company_id": farm }),
        )
        .await;
        let offers = format!("/sharing-links/{}/offers", link["id"].as_str().unwrap());
        owner_posts(
            &money.http,
            &farm_owner,
            &offers,
            json!({ "account_id": card }),
        )
        .await;
        Self {
            offer: format!("{offers}/{}", card.as_str().unwrap()),
            money,
            farm,
            farm_owner,
            card,
        }
    }

    fn body(&self) -> Value {
        json!({
            "title_id": self.money.title,
            "installment_number": 1,
            "account_id": self.card,
            "amount": 20_000,
            "settled_on": "2026-04-10",
            "version": 0
        })
    }

    async fn rows(&self) -> (i64, i64, i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.intercompany_payments),
                    (SELECT count(*) FROM finance.settlements),
                    (SELECT count(*) FROM finance.transactions),
                    (SELECT count(*) FROM finance.titles)",
        )
        .fetch_one(&self.money.http.pool)
        .await
        .unwrap()
    }

    async fn audits(&self) -> i64 {
        self.money
            .http
            .count(
                "SELECT count(*) FROM outbox.events
                 WHERE payload->'payload'->>'action' = 'finance.intercompany_payment.create'",
            )
            .await
    }
}

#[sqlx::test(migrations = false)]
async fn two_equal_intercompany_payments_at_once_write_both_sides_once(pool: PgPool) {
    let shared = Shared::new(&pool).await;

    shared
        .money
        .pair(PAY, &shared.money.clerk(PAYER), shared.body())
        .await;

    assert_eq!(shared.rows().await, (1, 1, 1, 3));
    assert_eq!(shared.audits().await, 2);
}

#[sqlx::test(migrations = false)]
async fn an_intercompany_key_answers_its_payment_after_the_offer_ended_and_the_month_closed(
    pool: PgPool,
) {
    let shared = Shared::new(&pool).await;
    let (clerk, key) = (shared.money.clerk(PAYER), Uuid::now_v7());
    let (status, saved) = shared.money.post(PAY, &clerk, key, shared.body()).await;
    assert_eq!(status, StatusCode::CREATED, "{saved}");
    let ended = shared
        .money
        .http
        .send(
            Method::DELETE,
            &shared.offer,
            &shared.farm_owner,
            None,
            Value::Null,
        )
        .await;
    assert!(ended.status().is_success());
    shared.money.close_april(shared.farm, &shared.card).await;

    let (status, again) = shared.money.post(PAY, &clerk, key, shared.body()).await;

    assert_eq!(status, StatusCode::OK, "{again}");
    assert_eq!(again, saved);
    assert_eq!(shared.rows().await, (1, 1, 1, 3));
}

#[sqlx::test(migrations = false)]
async fn an_intercompany_key_is_refused_once_reversed_with_another_body_or_without_permission(
    pool: PgPool,
) {
    let shared = Shared::new(&pool).await;
    let (clerk, key) = (shared.money.clerk(PAYER), Uuid::now_v7());
    let (_, saved) = shared.money.post(PAY, &clerk, key, shared.body()).await;
    let mut other = shared.body();
    other["amount"] = json!(1);

    let reused = shared.money.post(PAY, &clerk, key, other).await;
    let (forbidden, _) = shared
        .money
        .post(
            PAY,
            &shared.money.clerk(&["settlement:create"]),
            key,
            shared.body(),
        )
        .await;
    shared
        .money
        .owner_calls(
            Method::DELETE,
            PAY,
            &saved["data"]["id"],
            json!({ "reason": "Pagamento lançado errado" }),
        )
        .await;
    let reversed = shared.money.post(PAY, &clerk, key, shared.body()).await;

    assert_eq!(code(&reused), "idempotency_key_reused");
    assert_eq!(forbidden, StatusCode::FORBIDDEN);
    assert_eq!(code(&reversed), "idempotency_record_removed");
    assert_eq!(shared.rows().await, (1, 1, 1, 3));
}

#[sqlx::test(migrations = false)]
async fn an_intercompany_request_that_rolled_back_leaves_its_key_free(pool: PgPool) {
    let shared = Shared::new(&pool).await;

    shared
        .money
        .after_a_rollback(PAY, &shared.money.clerk(PAYER), shared.body())
        .await;

    assert_eq!(shared.rows().await, (1, 1, 1, 3));
    assert_eq!(shared.audits().await, 2);
}

#[sqlx::test(migrations = false)]
async fn an_intercompany_key_with_another_body_is_refused_while_the_first_is_in_flight(
    pool: PgPool,
) {
    let shared = Shared::new(&pool).await;

    shared
        .money
        .two_bodies_at_once(PAY, &shared.money.clerk(PAYER), shared.body())
        .await;

    assert_eq!(shared.rows().await, (1, 1, 1, 3));
    assert_eq!(shared.audits().await, 2);
}

#[sqlx::test(migrations = false)]
async fn the_same_intercompany_key_of_another_user_or_company_saves_its_own_payment(pool: PgPool) {
    let (shared, other) = (Shared::new(&pool).await, Shared::new(&pool).await);
    let (caller, key) = (Uuid::now_v7(), Uuid::now_v7());
    let company = shared.money.http.kit.company_id;

    for (shared, actor) in [
        (&shared, user(caller, company, PAYER)),
        (&shared, user(Uuid::now_v7(), company, PAYER)),
        (&other, user(caller, other.money.http.kit.company_id, PAYER)),
    ] {
        let mut body = shared.body();
        body["amount"] = json!(5_000);
        body.as_object_mut().unwrap().remove("version");
        let (status, answer) = shared.money.post(PAY, &actor, key, body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
    }

    assert_eq!(shared.rows().await.0, 3);
}

#[sqlx::test(migrations = false)]
async fn a_replay_tells_that_the_other_company_was_purged_only_to_who_reads(pool: PgPool) {
    let shared = Shared::new(&pool).await;
    let (clerk, key) = (shared.money.clerk(PAYER), Uuid::now_v7());
    let (_, saved) = shared.money.post(PAY, &clerk, key, shared.body()).await;
    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        repositories(&pool).unit_of_work,
        shared.money.http.kit.storage.clone(),
    )
    .handle(
        &system(shared.farm),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    let (status, hidden) = shared.money.post(PAY, &clerk, key, shared.body()).await;
    let reader =
        shared
            .money
            .clerk(&["settlement:create", "settlement:read", "shared_account:use"]);
    let (_, told) = shared.money.post(PAY, &reader, key, shared.body()).await;

    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden, saved);
    assert_eq!(told["data"]["other_company_purged"], true);
}
