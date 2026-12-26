//! AC-37: the preview of the card accounts from before the bills. It never writes.
use std::time::Instant;

use super::*;
use crate::application::usecases::card::preview::{
    PreviewCardAccountsRequest, PreviewCardAccountsUseCase,
};
use crate::infra::database::card_account_reader::PgCardAccountReader;

const PREVIEW: &str = "/card-accounts/preview";

struct Old {
    api: Api,
    bank: Value,
    card: Value,
}

impl Old {
    /// A bank with 10.000,00 and a card account of before, owing 300,00 since 2026-01-01.
    async fn new(pool: &PgPool) -> Self {
        let api = closing_api(pool).await;
        let bank = api.paying_bank().await;
        let card = api.old_card("Cartão antigo", -30_000).await;
        Self { api, bank, card }
    }

    async fn moves(&self, direction: &str, amount: i64, on: &str) -> Value {
        let category = match direction {
            "in" => "Venda de grão",
            _ => "Energia",
        };
        self.api
            .created(
                "/transactions",
                json!({
                    "account_id": self.card["id"], "direction": direction, "amount": amount,
                    "occurred_on": on, "description": "Lançamento",
                    "category_id": self.api.category(category).await
                }),
            )
            .await
    }

    async fn transfers(&self, from: &Value, to: &Value, amount: i64, on: &str) {
        self.api
            .created(
                &format!("{}/transfer", at("accounts", from)),
                json!({
                    "to_account_id": to["id"], "amount": amount, "occurred_on": on,
                    "description": "Pagamento"
                }),
            )
            .await;
    }

    fn credit(&self, opening: Value) -> Value {
        json!({ "cards": [{
            "account_id": self.card["id"], "kind": "credit",
            "credit": {
                "bank_account_id": self.bank["id"], "brand": "Bandeira Exemplo",
                "last_digits": "0000", "closing_day": 25, "due_day": 5, "opening": opening
            }
        }] })
    }

    async fn preview(&self, body: Value) -> Value {
        self.api.ok(Method::POST, PREVIEW, Some(body)).await["data"].clone()
    }
}

impl Api {
    async fn old_card(&self, name: &str, balance: i64) -> Value {
        self.created(
            "/accounts",
            json!({
                "name": name, "kind": "card", "opening_balance": balance,
                "opening_on": "2026-01-01"
            }),
        )
        .await
    }
}

fn open_bills(conversion: &Value) -> Vec<(&str, i64)> {
    conversion["bills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bill| {
            (
                bill["due_on"].as_str().unwrap(),
                bill["open_amount"].as_i64().unwrap(),
            )
        })
        .collect()
}

fn projected(balance: &Value, payables: &Value) -> i64 {
    balance.as_i64().unwrap() - payables.as_i64().unwrap()
}

#[sqlx::test(migrations = false)]
async fn ac_37_the_bills_the_account_would_have_owe_what_it_owes_today(pool: PgPool) {
    let old = Old::new(&pool).await;
    old.moves("out", 20_000, "2026-01-20").await;
    old.moves("out", 5_000, "2026-01-26").await;
    let title = old.api.bill_to_pay(7_000).await;
    old.api
        .created(
            "/settlements",
            json!({
                "title_id": title["id"], "version": 0, "installment_number": 1, "account_id": old.card["id"],
                "amount": 7_000, "settled_on": "2026-01-27"
            }),
        )
        .await;
    old.transfers(&old.bank, &old.card, 45_000, "2026-02-05")
        .await;
    old.api.bill_to_pay(1_000).await;

    let data = old
        .preview(old.credit(json!([
            { "month": "2025-12", "amount": 10_000 }, { "month": "2026-01", "amount": 20_000 }
        ])))
        .await;

    let block = &data["accounts"][0];
    assert_eq!(block["starts_on"], "2026-01-01");
    assert_eq!(block["last_closed_month"], Value::Null);
    assert_eq!(block["starting_debt"], 30_000);
    assert_eq!(block["purchases"], json!({ "count": 3, "amount": 32_000 }));
    assert_eq!(block["payments"], json!({ "count": 1, "amount": 45_000 }));
    assert_eq!(block["undecided"], json!({ "count": 0, "amount": 0 }));
    assert_eq!(block["dashboard_cards"], 2);
    let conversion = &block["conversion"];
    assert_eq!(conversion["convertible"], true, "{conversion}");
    assert_eq!(conversion["entries"], 5);
    assert_eq!(conversion["payments"][0]["bill_month"], "2025-12");
    assert_eq!(
        open_bills(conversion),
        [
            ("2026-01-05", 0),
            ("2026-02-05", 5_000),
            ("2026-03-05", 12_000)
        ]
    );
    assert_eq!(conversion["open_amount"], 17_000);
    assert_eq!(block["balance"], -17_000);
    assert_eq!(
        projected(&data["accounts_balance"], &data["open_payables"]),
        projected(
            &conversion["accounts_balance_after"],
            &conversion["open_payables_after"]
        )
    );
    assert_eq!(data["open_payables"], 1_000);
    assert_eq!(conversion["open_payables_after"], 18_000);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_moves_the_start_and_its_entries_into_the_starting_debt(pool: PgPool) {
    let old = Old::new(&pool).await;
    old.moves("out", 20_000, "2026-01-20").await;
    old.moves("in", 1_000, "2026-01-21").await;
    old.moves("out", 5_000, "2026-02-03").await;
    old.api
        .close(&old.card["id"], "2026-01-01", "counted")
        .await;

    let data = old
        .preview(old.credit(json!([{ "month": "2026-01", "amount": 49_000 }])))
        .await;

    let block = &data["accounts"][0];
    assert_eq!(block["last_closed_month"], "2026-01");
    assert_eq!(block["starts_on"], "2026-02-01");
    assert_eq!(block["starting_debt"], 49_000);
    assert_eq!(block["purchases"]["count"], 1);
    assert_eq!(block["undecided"]["count"], 0);
    assert_eq!(block["conversion"]["convertible"], true, "{block}");
}

#[sqlx::test(migrations = false)]
async fn what_the_system_cannot_read_is_listed_and_blocks(pool: PgPool) {
    let old = Old::new(&pool).await;
    let other = old.api.old_card("Outro cartão", 0).await;
    let income = old.moves("in", 1_000, "2026-01-10").await;
    old.transfers(&old.card, &old.bank, 2_000, "2026-01-11")
        .await;
    old.transfers(&other, &old.card, 3_000, "2026-01-12").await;

    let data = old
        .preview(old.credit(json!([{ "month": "2026-01", "amount": 30_000 }])))
        .await;

    let block = &data["accounts"][0];
    assert_eq!(block["undecided"], json!({ "count": 3, "amount": 2_000 }));
    let listed = block["undecided_movements"].as_array().unwrap();
    assert_eq!(listed[0]["transaction_id"], income["id"]);
    let reasons: Vec<&str> = listed
        .iter()
        .map(|movement| movement["reason"].as_str().unwrap())
        .collect();
    assert_eq!(reasons, ["income", "transfer_out", "transfer_from_card"]);
    let conversion = &block["conversion"];
    assert_eq!(conversion["convertible"], false);
    assert_eq!(conversion["difference"], 2_000);
    assert_eq!(conversion["blockers"], json!(["undecided", "difference"]));
}

#[sqlx::test(migrations = false)]
async fn a_credit_after_the_last_bill_or_a_wrong_starting_debt_blocks(pool: PgPool) {
    let old = Old::new(&pool).await;
    old.transfers(&old.bank, &old.card, 40_000, "2026-01-20")
        .await;
    let whole = json!([{ "month": "2026-01", "amount": 30_000 }]);
    let data = old.preview(old.credit(whole)).await;
    let conversion = &data["accounts"][0]["conversion"];
    assert_eq!(conversion["credit_left"], 10_000);
    assert_eq!(conversion["blockers"], json!(["credit_left"]));

    let data = old.preview(old.credit(json!([]))).await;
    let conversion = &data["accounts"][0]["conversion"];
    assert_eq!(conversion["difference"], -30_000);
    assert_eq!(conversion["blockers"], json!(["credit_left", "difference"]));

    let rich = old.api.old_card("A cartão com saldo", 500).await;
    let mut body = old.credit(json!([]));
    body["cards"][0]["account_id"] = rich["id"].clone();
    let data = old.preview(body).await;
    assert_eq!(data["accounts"][0]["starting_debt"], -500);
    assert_eq!(
        data["accounts"][0]["conversion"]["blockers"],
        json!(["starting_credit", "difference"])
    );
}

#[sqlx::test(migrations = false)]
async fn someone_elses_card_and_one_left_as_it_is_show_only_their_figures(pool: PgPool) {
    let old = Old::new(&pool).await;
    let credit = old.api.credit_card(&old.bank, NewCard::default()).await;
    for (body, answer) in [
        (json!({}), Value::Null),
        (
            json!({ "cards": [{ "account_id": old.card["id"], "kind": "other_person" }] }),
            json!("other_person"),
        ),
        (
            json!({ "cards": [{ "account_id": old.card["id"], "kind": "keep" }] }),
            json!("keep"),
        ),
    ] {
        let data = old.preview(body).await;
        let blocks = data["accounts"].as_array().unwrap();
        assert_eq!(blocks.len(), 1, "a card with bills has no block");
        assert_ne!(blocks[0]["account_id"], credit["credit"]["account_id"]);
        assert_eq!(blocks[0]["answer"], answer);
        assert_eq!(blocks[0]["conversion"], Value::Null);
        assert_eq!(blocks[0]["balance"], -30_000);
    }
}

#[sqlx::test(migrations = false)]
async fn the_answers_are_checked(pool: PgPool) {
    let old = Old::new(&pool).await;
    let good = old.credit(json!([]));
    let with = |field: &str, value: Value| {
        let mut body = good.clone();
        body["cards"][0]["credit"][field] = value;
        body
    };
    let twice = json!({ "cards": [good["cards"][0], good["cards"][0]] });
    let bank = json!({ "cards": [{ "account_id": old.bank["id"], "kind": "keep" }] });
    let unknown = json!({ "cards": [{ "account_id": old.card["id"], "kind": "debit" }] });
    let bare = json!({ "cards": [{ "account_id": old.card["id"], "kind": "credit" }] });
    let twice_a_month = json!([
        { "month": "2026-01", "amount": 1 }, { "month": "2026-01", "amount": 1 }
    ]);
    for (body, expected) in [
        (with("bank_account_id", json!(Uuid::now_v7())), not_found()),
        (
            with("bank_account_id", old.card["id"].clone()),
            refused("invalid"),
        ),
        (with("closing_day", json!(32)), refused("invalid")),
        (
            with("last_digits", json!("4111111111111111")),
            refused("invalid"),
        ),
        (with("opening", twice_a_month), refused("invalid")),
        (twice, refused("invalid")),
        (unknown, refused("invalid")),
        (bare, refused("invalid")),
        (bank, not_found()),
    ] {
        assert_eq!(
            old.api
                .error(Method::POST, PREVIEW, Some(body.clone()))
                .await,
            expected,
            "{body}"
        );
    }

    let another = old.api.another_company();
    assert_eq!(
        another.error(Method::POST, PREVIEW, Some(good)).await,
        not_found()
    );
    let empty = another.ok(Method::POST, PREVIEW, Some(json!({}))).await;
    assert_eq!(empty["data"]["accounts"], json!([]));
}

#[sqlx::test(migrations = false)]
async fn only_an_owner_in_their_own_session_sees_it(pool: PgPool) {
    let old = Old::new(&pool).await;
    let (status, _) = old
        .api
        .call(
            Some(&["account:read", "title:read", "account:update"]),
            Method::POST,
            PREVIEW,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let usecase = PreviewCardAccountsUseCase::new(
        Arc::new(PgCardAccountReader::new(pool.clone())),
        Arc::new(FakeSavedDashboardCards),
    );
    let owner = old.api.as_owner();
    let asked = || PreviewCardAccountsRequest {
        answers: Vec::new(),
    };
    assert!(usecase.handle(&owner, asked()).await.is_ok());
    let by_the_assistant = owner.with_assistant_connection(Uuid::now_v7());
    assert!(matches!(
        usecase.handle(&by_the_assistant, asked()).await,
        Err(shared_kernel::UseCaseError::ForbiddenBecause { .. })
    ));
}

/// Every row of the module and of the outbox, by table.
async fn rows(pool: &PgPool) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('%I.%I', schemaname, tablename) FROM pg_tables
         WHERE schemaname IN ('finance', 'outbox') ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut counted = Vec::new();
    for table in tables {
        let count =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(pool)
                .await
                .unwrap();
        counted.push((table, count));
    }
    counted
}

#[sqlx::test(migrations = false)]
async fn the_preview_writes_nothing(pool: PgPool) {
    let old = Old::new(&pool).await;
    old.moves("out", 20_000, "2026-01-20").await;
    let before = rows(&pool).await;
    assert!(before.len() > 10);

    let body = old.credit(json!([{ "month": "2026-01", "amount": 30_000 }]));
    let first = old.preview(body.clone()).await;

    assert_eq!(first["accounts"][0]["conversion"]["convertible"], true);
    assert_eq!(rows(&pool).await, before);
    assert_eq!(old.preview(body).await, first);
}

/// ADR 0053 D12: 12,000 purchases and 120 transfers on one card, beside 60,000 other movements.
#[sqlx::test(migrations = false)]
async fn a_card_with_ten_years_is_read_quickly(pool: PgPool) {
    let old = Old::new(&pool).await;
    let (card, bank): (Uuid, Uuid) = (
        id(&old.card).parse().unwrap(),
        id(&old.bank).parse().unwrap(),
    );
    let category: Uuid = old.api.category("Energia").await.parse().unwrap();
    for (sql, account) in [
        (
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             SELECT gen_random_uuid(), $1, $2, 'out', 1000, '2026-01-01'::date + n % 3600, 'x',
                    'manual', $3, now()
             FROM generate_series(1, 12000) n",
            card,
        ),
        (
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                category_id, created_at)
             SELECT gen_random_uuid(), $1, $2, 'out', 1, '2026-01-01'::date + n % 3600, 'x',
                    'manual', $3, now()
             FROM generate_series(1, 60000) n",
            bank,
        ),
    ] {
        sqlx::query(sql)
            .bind(old.api.company_id)
            .bind(account)
            .bind(category)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         SELECT gen_random_uuid(), $1, side.account_id, side.direction, 90000,
                '2026-02-05'::date + n * 30, 'x', 'transfer', pair.id, now()
         FROM (SELECT n, gen_random_uuid() AS id FROM generate_series(0, 119) n) pair
         CROSS JOIN (VALUES ($2::uuid, 'in'), ($3::uuid, 'out')) side (account_id, direction)",
    )
    .bind(old.api.company_id)
    .bind(card)
    .bind(bank)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::raw_sql("ANALYZE finance.transactions")
        .execute(&pool)
        .await
        .unwrap();

    let body = old.credit(json!([{ "month": "2026-01", "amount": 30_000 }]));
    let started = Instant::now();
    let data = old.preview(body).await;
    let took = started.elapsed();
    println!("preview of 12,000 purchases and 120 transfers: {took:?}");

    let block = &data["accounts"][0];
    assert_eq!(block["purchases"]["count"], 12_000);
    assert_eq!(block["payments"]["count"], 120);
    let conversion = &block["conversion"];
    assert_eq!(
        conversion["convertible"], true,
        "{}",
        conversion["blockers"]
    );
    assert_eq!(conversion["open_amount"], 1_230_000);
    assert!(took.as_secs() < 5, "{took:?}");
}
