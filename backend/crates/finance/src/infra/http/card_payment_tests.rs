use chrono::Duration;
use shared_kernel::events::ActionPerformed;

use super::*;
use crate::application::ports::fakes::owner_count::FakeOwnerCount;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::usecases::fixtures::inbox;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::export::export_company;
use crate::infra::database::queries::find_payroll_record_ids;

const CONFLICT: &str = "O valor em aberto desta fatura mudou. Confira e tente de novo.";

fn payment(account: &Value, amount: i64, expected: i64, on: &str) -> Value {
    json!({
        "account_id": account["id"], "amount": amount, "expected_open_amount": expected,
        "paid_on": on
    })
}

/// The API with the routes that close a month.
async fn closing_api(pool: &PgPool) -> Api {
    let mut api = api(pool).await;
    api.router = api.router.clone().merge(statements_router(
        pool.clone(),
        api.partners.clone(),
        api.members.clone(),
        Arc::new(FakeOwnerCount::default()),
        api.plantings.clone(),
    ));
    api
}

impl Api {
    /// The card's bill by its due date.
    async fn bill_due(&self, card: &Value, due_on: &str) -> Value {
        let bills = self
            .ok(
                Method::GET,
                &format!("{}/bills?per_page=100", at("cards", card)),
                None,
            )
            .await;
        bills["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|bill| bill["due_on"] == due_on)
            .unwrap()
            .clone()
    }

    async fn pay(&self, bill: &Value, body: Value) -> Value {
        self.created(&format!("{}/payments", at("card-bills", bill)), body)
            .await
    }

    async fn try_pay(&self, bill: &Value, body: Value) -> (StatusCode, Value) {
        self.owner(
            Method::POST,
            &format!("{}/payments", at("card-bills", bill)),
            Some(body),
        )
        .await
    }

    async fn first_close(&self, account_id: &Value, month: &str) {
        self.ok(
            Method::PATCH,
            &format!("/accounts/{}/close-settings", account_id.as_str().unwrap()),
            Some(json!({ "first_close_month": month, "version": 0 })),
        )
        .await;
    }

    async fn close_month(
        &self,
        account_id: &Value,
        month: &str,
        typed: i64,
    ) -> (StatusCode, Value) {
        self.owner(
            Method::POST,
            &format!("/accounts/{}/period-closes", account_id.as_str().unwrap()),
            Some(json!({ "month": month, "counted_balance_cents": typed })),
        )
        .await
    }

    /// AC-40: what the card's bills have open, less the credit left, is minus its balance.
    async fn assert_the_bills_are_the_balance(&self, card: &Value) {
        let (open, credit): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(open_amount), 0)::bigint,
                    COALESCE((array_agg(credit_out ORDER BY month DESC))[1], 0)::bigint
             FROM finance.card_bill_figures($1)",
        )
        .bind(id(card).parse::<Uuid>().unwrap())
        .fetch_one(&self.pool)
        .await
        .unwrap();
        assert_eq!(
            open - credit,
            -self.balance_of(&card["credit"]["account_id"]).await,
            "open {open}, credit {credit}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn ac_17_a_bill_is_paid_in_parts_with_interest_apart(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;

    let tomorrow = (today() + Duration::days(1)).to_string();
    let (status, refusal) = api
        .try_pay(&bill, payment(&bank, 40_000, 100_000, &tomorrow))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refusal}");
    assert_eq!(refusal["error"]["field"], "paid_on");
    let part = api
        .pay(&bill, payment(&bank, 40_000, 100_000, "2026-02-04"))
        .await;
    let after_part = api.bill_due(&card, "2026-02-05").await;
    let mut rest = payment(&bank, 60_000, 60_000, "2026-02-08");
    rest["interest"] = json!(2_000);
    rest["interest_category_id"] = json!(api.category("Energia").await);
    let rest = api.pay(&bill, rest).await;
    let after = api.bill_due(&card, "2026-02-05").await;

    assert_eq!(
        part,
        json!({
            "id": part["id"], "amount": 40_000, "interest": 0, "paid_on": "2026-02-04",
            "account_id": bank["id"], "account_name": "Banco Exemplo", "reversed": false,
            "missing_receipt": true, "documents_restricted": false
        })
    );
    assert_eq!(rest["interest"], 2_000);
    assert_eq!(
        (
            &after_part["paid"],
            &after_part["open_amount"],
            &after_part["state"]
        ),
        (&json!(40_000), &json!(60_000), &json!("overdue"))
    );
    assert_eq!(
        (&after["total"], &after["open_amount"], &after["state"]),
        (&json!(100_000), &json!(0), &json!("paid"))
    );
    assert_eq!(api.balance_of(&bank["id"]).await, 1_000_000 - 102_000);
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
    let detail = api.ok(Method::GET, &at("card-bills", &bill), None).await;
    assert_eq!(detail["data"]["payments"], json!([part, rest]));

    let lines = api
        .ok(
            Method::GET,
            &format!("/transactions?account_id={}", id(&bank)),
            None,
        )
        .await;
    let lines = lines["data"].as_array().unwrap();
    assert_eq!(lines.len(), 3);
    let paying: Vec<&Value> = lines
        .iter()
        .filter(|line| line["origin"] == "card_bill")
        .collect();
    assert_eq!(paying.len(), 2);
    for line in paying {
        assert_eq!(line["counterpart_account_name"], "Cartão Exemplo");
        assert_eq!(line["category_id"], Value::Null);
        assert_eq!(
            line["description"],
            "Pagamento da fatura Cartão Exemplo, vencimento 05/02/2026"
        );
    }
    let interest = lines
        .iter()
        .find(|line| line["origin"] == "manual")
        .unwrap();
    assert_eq!(interest["amount"], 2_000);
    assert_eq!(interest["category_name"], "Energia");
}

#[sqlx::test(migrations = false)]
async fn a_wrong_payment_of_a_bill_writes_nothing(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                controlled_from: "2026-01-10",
                ..NewCard::default()
            },
        )
        .await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let own = json!({ "id": card["credit"]["account_id"] });
    let missing = json!({ "id": Uuid::now_v7() });
    let with = |field: &str, value: Value| {
        let mut body = payment(&bank, 1_000, 1_000, "2026-02-05");
        body[field] = value;
        body
    };
    let interest = |category: Value| {
        let mut body = with("interest", json!(100));
        body["interest_category_id"] = category;
        body
    };

    let (status, over) = api
        .try_pay(&bill, payment(&bank, 1_001, 1_000, "2026-02-05"))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(over["error"]["code"], "card_bill_overpaid");
    assert_eq!(
        over["error"]["message"],
        "O valor passa do que falta pagar desta fatura."
    );
    let (status, stale) = api
        .try_pay(&bill, payment(&bank, 500, 900, "2026-02-05"))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(stale["error"]["code"], "conflict");
    assert_eq!(stale["error"]["message"], CONFLICT);
    for (body, status, code) in [
        (payment(&bank, 0, 1_000, "2026-02-05"), 422, "invalid"),
        (payment(&bank, -5, 1_000, "2026-02-05"), 422, "invalid"),
        (payment(&own, 1_000, 1_000, "2026-02-05"), 422, "invalid"),
        (
            payment(&missing, 1_000, 1_000, "2026-02-05"),
            404,
            "not_found",
        ),
        (
            payment(&bank, 1_000, 1_000, "2026-01-09"),
            422,
            "card_before_start",
        ),
        (with("interest", json!(-1)), 422, "invalid"),
        (with("interest", json!(100)), 422, "invalid"),
        (
            with("interest_category_id", json!(api.category("Energia").await)),
            422,
            "invalid",
        ),
        (interest(json!(Uuid::now_v7())), 404, "not_found"),
        (
            interest(json!(api.category("Venda de grão").await)),
            422,
            "category_kind_mismatch",
        ),
    ] {
        let (found, answer) = api.try_pay(&bill, body.clone()).await;
        assert_eq!(
            (found.as_u16(), answer["error"]["code"].as_str().unwrap()),
            (status, code),
            "{body}"
        );
    }
    assert_eq!(api.count("card_bill_payments").await, 0);
    assert_eq!(api.balance_of(&bank["id"]).await, 1_000_000);
}

#[sqlx::test(migrations = false)]
async fn two_equal_payments_of_a_part_at_once_pay_once(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let body = payment(&bank, 40_000, 100_000, "2026-02-05");

    let (one, other) = tokio::join!(
        api.try_pay(&bill, body.clone()),
        api.try_pay(&bill, body.clone())
    );

    let mut statuses = [one.0.as_u16(), other.0.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let refused = if one.0 == StatusCode::CONFLICT {
        one.1
    } else {
        other.1
    };
    assert_eq!(refused["error"]["message"], CONFLICT);
    assert_eq!(api.count("card_bill_payments").await, 1);
    assert_eq!(api.balance_of(&bank["id"]).await, 960_000);
}

/// The loser of a race finds the amount changed only under the card's lock.
#[sqlx::test(migrations = false)]
async fn a_payment_that_waited_for_another_reads_the_amount_under_the_lock(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let mut held = pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM finance.credit_cards WHERE card_id = $1 FOR UPDATE")
        .bind(id(&card).parse::<Uuid>().unwrap())
        .execute(&mut *held)
        .await
        .unwrap();
    let body = payment(&bank, 40_000, 100_000, "2026-02-05");

    let (one, other, _) = tokio::join!(
        api.try_pay(&bill, body.clone()),
        api.try_pay(&bill, body.clone()),
        async {
            tokio::time::sleep(std::time::Duration::from_millis(1_500)).await;
            held.commit().await.unwrap();
        }
    );

    let (paid, refused) = if one.0 == StatusCode::CREATED {
        (one, other)
    } else {
        (other, one)
    };
    assert_eq!(paid.0, StatusCode::CREATED);
    assert_eq!(refused.0, StatusCode::CONFLICT);
    assert_eq!(refused.1["error"]["message"], CONFLICT);
    assert_eq!(api.count("card_bill_payments").await, 1);
}

#[sqlx::test(migrations = false)]
async fn undoing_a_payment_brings_the_debt_back_with_its_interest(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let bought = api.bought(&card, 9_000, "2026-01-20", 3).await;
    let bill = api.bill_due(&card, "2026-03-05").await;
    let mut body = payment(&bank, 3_000, 3_000, "2026-03-05");
    body["interest"] = json!(50);
    body["interest_category_id"] = json!(api.category("Energia").await);
    let paid = api.pay(&bill, body).await;

    let (status, answer) = api
        .owner(Method::DELETE, &at("settlements", &bought), reversal())
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"]["code"], "card_bill_has_payment");
    assert_eq!(
        answer["error"]["message"],
        "A fatura que vence em 05/03/2026 já tem pagamento. Estorne o pagamento da fatura antes."
    );
    let sides: Vec<Uuid> = sqlx::query_scalar(
        "SELECT unnest(ARRAY[bank_transaction_id, card_transaction_id, interest_transaction_id])
         FROM finance.card_bill_payments WHERE company_id = $1",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(sides.len(), 3);
    for side in &sides {
        let uri = format!("/transactions/{side}");
        for (method, body) in [
            (
                Method::PATCH,
                Some(json!({ "version": 0, "description": "Outro texto" })),
            ),
            (Method::DELETE, reversal()),
        ] {
            assert_eq!(
                api.error(method.clone(), &uri, body).await,
                refused("transaction_of_card_bill"),
                "{method}"
            );
        }
    }

    let undo = at("card-bill-payments", &paid);
    let (status, _) = api.owner(Method::DELETE, &undo, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        api.error(Method::DELETE, &undo, None).await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );
    let open = api.bill_due(&card, "2026-03-05").await;
    assert_eq!(open["open_amount"], 3_000);
    assert_eq!(api.balance_of(&bank["id"]).await, 1_000_000);
    let detail = api.ok(Method::GET, &at("card-bills", &bill), None).await;
    assert_eq!(detail["data"]["payments"][0]["reversed"], true);
    assert_eq!(detail["data"]["payments"][0]["interest"], 50);
    api.ok(Method::DELETE, &at("settlements", &bought), reversal())
        .await;
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac_30_only_the_paying_accounts_month_refuses_a_payment(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    api.close(&card["credit"]["account_id"], "2026-02-01", "counted")
        .await;

    let paid = api
        .pay(&bill, payment(&bank, 400, 1_000, "2026-02-05"))
        .await;
    let (undone, _) = api
        .owner(Method::DELETE, &at("card-bill-payments", &paid), None)
        .await;
    let again = api
        .pay(&bill, payment(&bank, 400, 1_000, "2026-02-05"))
        .await;
    api.close(&bank["id"], "2026-02-01", "counted").await;
    let (status, refusal) = api
        .try_pay(&bill, payment(&bank, 600, 600, "2026-02-06"))
        .await;

    assert_eq!(undone, StatusCode::NO_CONTENT);
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refusal["error"]["code"], "period_closed");
    assert_eq!(
        refusal["error"]["message"],
        "A conta Banco Exemplo está fechada em 02/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta."
    );
    assert_eq!(
        api.error(Method::DELETE, &at("card-bill-payments", &again), None)
            .await,
        refused("period_closed")
    );
    api.pay(&bill, payment(&bank, 600, 600, "2026-03-01")).await;
}

#[sqlx::test(migrations = false)]
async fn ac_32_the_card_closes_by_the_printed_total(pool: PgPool) {
    let api = closing_api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let account = &card["credit"]["account_id"];
    api.bought(&card, 40_000, "2026-01-20", 1).await;
    api.bought(&card, 5_000, "2026-01-28", 1).await;
    api.first_close(account, "2026-01").await;

    let (status, differs) = api.close_month(account, "2026-01", 45_000).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(differs["error"]["code"], "counted_balance_differs");
    assert_eq!(
        differs["error"]["message"],
        "O total da fatura (R$ 450,00) difere do sistema (R$ 400,00). Acerte a fatura antes de fechar."
    );
    let (status, closed) = api.close_month(account, "2026-01", 40_000).await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");
    assert_eq!(closed["data"]["compared_source"], "bill");
    assert_eq!(closed["data"]["system_balance_cents"], 40_000);
    let (status, _) = api.close_month(account, "2026-02", 5_000).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = api.close_month(account, "2026-03", 0).await;
    assert_eq!(status, StatusCode::CREATED, "a month nothing entered");

    let title = api.bill_to_pay(300).await;
    assert_eq!(
        api.error(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 300, "2026-03-27", 1))
        )
        .await,
        refused("period_closed")
    );
    api.created(
        "/settlements",
        purchase(&title, &card, 300, "2026-04-01", 2),
    )
    .await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api
        .pay(&bill, payment(&bank, 40_000, 40_000, "2026-02-05"))
        .await;
    let (undone, _) = api
        .owner(Method::DELETE, &at("card-bill-payments", &paid), None)
        .await;
    assert_eq!(undone, StatusCode::NO_CONTENT);
    api.assert_the_bills_are_the_balance(&card).await;
}

/// A credit on a bill arrives with C3; here it is written straight in the tables.
async fn credit_on(api: &Api, card: &Value, bill: &Value, amount: i64, on: &str) {
    let ids = format!(
        "'{}'::uuid, '{}'::uuid",
        api.company_id,
        card["credit"]["account_id"].as_str().unwrap()
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "WITH t AS (
           INSERT INTO finance.transactions
             (id, company_id, account_id, direction, amount, occurred_on, description, origin,
              origin_id, created_at)
           SELECT gen_random_uuid(), {ids}, 'in', {amount}, '{on}', 'x', 'card_refund',
                  gen_random_uuid(), now()
           RETURNING id, company_id
         )
         SELECT set_config('test.credit', id::text, false) FROM t;
         INSERT INTO finance.card_entries (id, company_id, card_id, kind, transaction_id, created_at)
         VALUES (current_setting('test.credit')::uuid, '{company}', '{card}', 'credit',
                 current_setting('test.credit')::uuid, now());
         INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         VALUES (current_setting('test.credit')::uuid, 1, '{company}', '{bill}', -{amount});",
        company = api.company_id,
        card = id(card),
        bill = id(bill),
    )))
    .execute(&api.pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn undoing_a_payment_of_a_removed_card_says_why_it_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api
        .pay(&bill, payment(&bank, 1_000, 1_000, "2026-02-05"))
        .await;
    let (status, _) = api.owner(Method::DELETE, &at("cards", &card), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let before = api.balance_of(&bank["id"]).await;

    assert_eq!(
        api.error(Method::DELETE, &at("card-bill-payments", &paid), None)
            .await,
        refused("card_removed")
    );
    assert_eq!(api.balance_of(&bank["id"]).await, before);
}

#[sqlx::test(migrations = false)]
async fn a_payment_from_a_removed_account_is_undone_only_after_the_restore(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let paying = api
        .created(
            "/accounts",
            json!({
                "name": "Banco antigo", "kind": "bank", "opening_balance": 1_000,
                "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "0001", "number": "1111-1" }
            }),
        )
        .await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api
        .pay(&bill, payment(&paying, 1_000, 1_000, "2026-02-05"))
        .await;
    api.ok(Method::DELETE, &at("accounts", &paying), None).await;
    let undo = at("card-bill-payments", &paid);

    let (status, body) = api.owner(Method::DELETE, &undo, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["field"], "account_id", "{body}");
    assert_eq!(
        api.bill_due(&card, "2026-02-05").await["open_amount"],
        0,
        "the bill stays paid"
    );

    let removed = api.ok(Method::GET, "/accounts/removed", None).await;
    api.ok(
        Method::POST,
        &format!("{}/restore", at("accounts", &paying)),
        Some(json!({ "version": removed["data"][0]["version"] })),
    )
    .await;
    let (status, body) = api.owner(Method::DELETE, &undo, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(api.balance_of(&paying["id"]).await, 1_000);
}

#[sqlx::test(migrations = false)]
async fn undoing_a_payment_behind_the_credit_of_a_checked_bill_is_refused(pool: PgPool) {
    let api = closing_api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let account = &card["credit"]["account_id"];
    api.bought(&card, 40_000, "2026-01-20", 1).await;
    api.bought(&card, 50_000, "2026-02-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let paid = api
        .pay(&bill, payment(&bank, 40_000, 40_000, "2026-02-05"))
        .await;
    credit_on(&api, &card, &bill, 10_000, "2026-01-22").await;
    api.assert_the_bills_are_the_balance(&card).await;
    api.first_close(account, "2026-02").await;
    let (status, differs) = api.close_month(account, "2026-02", 50_000).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{differs}");
    let (status, closed) = api.close_month(account, "2026-02", 40_000).await;
    assert_eq!(status, StatusCode::CREATED, "{closed}");

    let undo = at("card-bill-payments", &paid);
    let (status, kept) = api.owner(Method::DELETE, &undo, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(kept["error"]["code"], "card_credit_in_closed_bill");
    assert_eq!(
        kept["error"]["message"],
        "Desfazer este pagamento muda a fatura já conferida em 02/2026. O dono precisa reabrir o cartão nesse mês antes."
    );
    api.ok(
        Method::POST,
        &format!(
            "/accounts/{}/period-closes/2026-02/reopen",
            account.as_str().unwrap()
        ),
        Some(json!({ "reason": "Pagamento lançado na fatura errada." })),
    )
    .await;
    let (status, _) = api.owner(Method::DELETE, &undo, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn a_late_purchase_and_the_closing_of_its_bill_never_both_win(pool: PgPool) {
    let api = closing_api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let account = &card["credit"]["account_id"];
    api.bought(&card, 40_000, "2026-01-10", 1).await;
    api.first_close(account, "2026-01").await;
    let title = api.bill_to_pay(500).await;

    let (late, closed) = tokio::join!(
        api.owner(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 500, "2026-01-12", 1))
        ),
        api.close_month(account, "2026-01", 40_000)
    );

    let answers = (late.0.as_u16(), closed.0.as_u16());
    assert!(
        matches!(answers, (201, 409 | 422) | (409 | 422, 201)),
        "{answers:?} {} {}",
        late.1,
        closed.1
    );
    let changed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.account_period_closes c
         JOIN finance.credit_cards k ON k.account_id = c.account_id
         JOIN LATERAL finance.card_bill_figures(k.card_id) f ON f.month = c.month
         WHERE c.system_balance <> f.total - f.credit_in",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(changed, 0);
}

#[sqlx::test(migrations = false)]
async fn paying_a_bill_changes_no_report_except_by_the_interest(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 100_000, "2026-01-20", 2).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let reports = async || {
        let mut read = Vec::new();
        for report in ["categories", "expenses"] {
            read.push(
                api.ok(
                    Method::GET,
                    &format!("/finance/reports/{report}?from=2026-01-01&to=2026-03-31"),
                    None,
                )
                .await,
            );
        }
        read
    };
    let capacity = async || {
        api.ok(Method::GET, "/finance/reports/receiving-capacity", None)
            .await["data"]["cash"]
            .as_i64()
            .unwrap()
    };
    let before = reports().await;
    let cash = capacity().await;
    assert!(json!(before).to_string().contains("100000"));
    assert_eq!(cash, 900_000, "the open bills are subtracted once");

    api.pay(&bill, payment(&bank, 50_000, 50_000, "2026-02-05"))
        .await;
    assert_eq!(reports().await, before);
    assert_eq!(capacity().await, cash);

    let second = api.bill_due(&card, "2026-03-05").await;
    let mut late = payment(&bank, 50_000, 50_000, "2026-03-09");
    late["interest"] = json!(777);
    late["interest_category_id"] = json!(api.category("Energia").await);
    api.pay(&second, late).await;
    let after = reports().await;
    assert_ne!(after, before);
    assert!(json!(after).to_string().contains("100777"));
    assert_eq!(capacity().await, cash - 777);
}

/// A small reproducible generator: the same sequence in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % sides) as i64
    }
}

async fn random_member(api: &Api, bank: &Value, card: &Value, seed: u64) {
    let mut dice = Dice(seed);
    let mut purchases = Vec::new();
    let mut payments = Vec::new();
    for _ in 0..25 {
        let (status, answer) = match dice.roll(6) {
            0..=2 => {
                let amount = 100 + dice.roll(90_000);
                let title = api.bill_to_pay(amount).await;
                let on = format!("2026-0{}-{:02}", 1 + dice.roll(4), 1 + dice.roll(28));
                let parts = 1 + dice.roll(6) as i16;
                api.owner(
                    Method::POST,
                    "/settlements",
                    Some(purchase(&title, card, amount, &on, parts)),
                )
                .await
            }
            3 => {
                let Some(purchase) = purchases.pop() else {
                    continue;
                };
                api.owner(
                    Method::DELETE,
                    &format!("/settlements/{purchase}"),
                    reversal(),
                )
                .await
            }
            4 => {
                let bills = api
                    .ok(
                        Method::GET,
                        &format!("{}/bills?per_page=100", at("cards", card)),
                        None,
                    )
                    .await;
                let open: Vec<&Value> = bills["data"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|bill| bill["open_amount"].as_i64().unwrap() > 0)
                    .collect();
                if open.is_empty() {
                    continue;
                }
                let bill = open[dice.roll(open.len() as u64) as usize];
                let owed = bill["open_amount"].as_i64().unwrap();
                let amount = 1 + dice.roll(owed as u64);
                api.try_pay(bill, payment(bank, amount, owed, "2026-05-10"))
                    .await
            }
            _ => {
                let Some(payment) = payments.pop() else {
                    continue;
                };
                api.owner(
                    Method::DELETE,
                    &format!("/card-bill-payments/{payment}"),
                    None,
                )
                .await
            }
        };
        assert!(
            matches!(status.as_u16(), 200 | 201 | 204 | 409 | 422),
            "{status} {answer}"
        );
        if status == StatusCode::CREATED {
            if answer["data"]["paid_on"].is_null() {
                purchases.push(id(&answer["data"]));
            } else {
                payments.push(id(&answer["data"]));
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn ac_40_after_any_sequence_the_bills_are_the_balance(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                opening: &[("2026-01-01", 12_345), ("2026-03-01", 678)],
                ..NewCard::default()
            },
        )
        .await;
    api.assert_the_bills_are_the_balance(&card).await;

    for round in 1..=3 {
        tokio::join!(
            random_member(&api, &bank, &card, round),
            random_member(&api, &bank, &card, round * 7_919)
        );
        api.assert_the_bills_are_the_balance(&card).await;
    }

    assert!(api.count("card_entries").await > 20);
    assert!(api.count("card_bill_payments").await > 5);
    let all = api.ok(Method::GET, "/payables", None).await;
    let titles = api.ok(Method::GET, "/titles?kind=payable", None).await;
    let bills: i64 = api.bills(&card).await.iter().map(|(_, _, open)| open).sum();
    assert_eq!(
        all["meta"]["totals"]["open_amount"].as_i64().unwrap(),
        titles["meta"]["totals"]["open_amount"].as_i64().unwrap() + bills
    );
}

#[sqlx::test(migrations = false)]
async fn paying_and_undoing_need_their_permissions_and_company(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 1_000, "2026-01-20", 1).await;
    let bill = api.bill_due(&card, "2026-02-05").await;
    let pay = format!("{}/payments", at("card-bills", &bill));
    let body = payment(&bank, 400, 1_000, "2026-02-05");

    let (status, _) = api
        .call(
            Some(&["settlement:delete", "title:read"]),
            Method::POST,
            &pay,
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, paid) = api
        .call(
            Some(&["settlement:create"]),
            Method::POST,
            &pay,
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let undo = at("card-bill-payments", &paid["data"]);
    let (status, _) = api
        .call(Some(&["settlement:create"]), Method::DELETE, &undo, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let mut other = super::api(&pool).await;
    other.company_id = Uuid::now_v7();
    let missing = (StatusCode::NOT_FOUND, "not_found".to_string());
    assert_eq!(other.error(Method::POST, &pay, Some(body)).await, missing);
    assert_eq!(other.error(Method::DELETE, &undo, None).await, missing);
    assert_eq!(api.count("card_bill_payments").await, 1);
}

/// A card with a purchase in two installments paid by a payroll title, a debt it already had,
/// a payment undone and a payment with interest.
async fn used_card(api: &Api, bank: &Value) -> (Value, Value) {
    let card = api
        .credit_card(
            bank,
            NewCard {
                opening: &[("2026-01-01", 700)],
                ..NewCard::default()
            },
        )
        .await;
    let bought = api.bought(&card, 1_000, "2026-01-20", 2).await;
    let bill = api.bill_due(&card, "2026-03-05").await;
    let undone = api.pay(&bill, payment(bank, 100, 500, "2026-03-04")).await;
    api.owner(Method::DELETE, &at("card-bill-payments", &undone), None)
        .await;
    let mut body = payment(bank, 500, 500, "2026-03-05");
    body["interest"] = json!(30);
    body["interest_category_id"] = json!(api.category("Energia").await);
    api.pay(&bill, body).await;
    (card, bought)
}

#[sqlx::test(migrations = false)]
async fn ac_43_the_export_has_the_cards_bills_and_payments(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let (card, bought) = used_card(&api, &bank).await;
    let account = card["credit"]["account_id"].as_str().unwrap();

    let files = export_company(&pool, api.company_id).await.unwrap();
    let lines = |path: &str| -> Vec<String> {
        let entry = files.iter().find(|entry| entry.path() == path).unwrap();
        String::from_utf8(entry.bytes().to_vec())
            .unwrap()
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect()
    };

    let cards = lines("financeiro/cartoes.csv");
    assert_eq!(cards.len(), 1);
    assert!(cards[0].starts_with(&format!("{};Cartão Exemplo;Crédito;", id(&card))));
    assert!(
        cards[0].contains(&format!(";;{account};01/01/2026;")),
        "{}",
        cards[0]
    );
    assert_eq!(
        lines("financeiro/fechamento_dos_cartoes.csv")[0]
            .split(';')
            .skip(2)
            .collect::<Vec<_>>(),
        ["25", "5"]
    );
    assert_eq!(lines("financeiro/faturas_dos_cartoes.csv").len(), 2);
    assert!(
        lines("financeiro/faturas_dos_cartoes.csv")
            .iter()
            .any(|line| line.contains(";05/03/2026;5,00;5,00;0,00;0,00;0,00;"))
    );
    let entries = lines("financeiro/lancamentos_das_faturas.csv");
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries
            .iter()
            .filter(|line| line.contains(";Compra;"))
            .count(),
        2
    );
    assert!(
        entries
            .iter()
            .any(|line| line.contains(";Valor já devido;;1;"))
    );
    let payments = lines("financeiro/pagamentos_das_faturas.csv");
    assert_eq!(payments.len(), 2);
    assert_eq!(
        payments.iter().filter(|line| line.ends_with(';')).count(),
        1
    );
    assert!(lines("financeiro/saldos_passados_entre_faturas.csv").is_empty());
    let settlement = lines("financeiro/baixas.csv")
        .into_iter()
        .find(|line| line.starts_with(&id(&bought)))
        .unwrap();
    assert!(settlement.ends_with(&format!(";{};;;", id(&card))));
    assert_eq!(
        lines("financeiro/lancamentos.csv")
            .iter()
            .filter(|line| line.contains(";Pagamento de fatura;"))
            .count(),
        4
    );
}

#[sqlx::test(migrations = false)]
async fn ac_43_the_companys_purge_takes_its_cards_and_no_one_elses(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    used_card(&api, &bank).await;
    api.close(&bank["id"], "2026-03-01", "counted").await;
    let purged = api.company_id;
    let other = super::api(&pool).await;
    let bank = other.paying_bank().await;
    used_card(&other, &bank).await;
    let repository = PgCompanyDataRepository::new(pool.clone());
    let counts = repository.count(purged).await.unwrap();
    assert_eq!(
        (
            counts.credit_cards,
            counts.card_bills,
            counts.card_entries,
            counts.card_bill_payments
        ),
        (1, 2, 2, 2)
    );

    let done = repository
        .purge(
            purged,
            &ActionPerformed::new(
                &Actor::user(None, api.user_id, purged, true, BTreeSet::new()),
                "finance.company_purged",
                "company",
                purged,
            ),
            &inbox("finance.company_purged"),
        )
        .await
        .unwrap();

    assert!(done);
    assert!(repository.count(purged).await.unwrap().is_empty());
    for table in ["card_installments", "credit_card_terms", "credit_cards"] {
        assert_eq!(api.count(table).await, 0, "{table}");
        assert_ne!(other.count(table).await, 0, "{table}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_payroll_title_paid_by_card_is_known_with_its_entry(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let (_, bought) = used_card(&api, &bank).await;
    let entries: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.card_entries WHERE company_id = $1 AND kind = 'purchase'",
    )
    .bind(api.company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        find_payroll_record_ids(&pool, api.company_id)
            .await
            .unwrap()
            .is_empty()
    );

    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true WHERE id =
           (SELECT t.category_id FROM finance.titles t WHERE t.id = $1)",
    )
    .bind(
        bought["title_id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let found = find_payroll_record_ids(&pool, api.company_id)
        .await
        .unwrap();
    assert_eq!(entries.len(), 1);
    assert!(found.contains(&entries[0]));
    assert!(found.contains(&id(&bought).parse().unwrap()));
}

#[path = "card_payment_document_tests.rs"]
mod documents;

#[path = "card_retry_tests.rs"]
mod retries;
