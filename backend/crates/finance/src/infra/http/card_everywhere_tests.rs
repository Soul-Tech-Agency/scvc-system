//! AC-26 and AC-27: the company's cards wherever the system asks which account paid or received.
use super::*;

const DAY: &str = "2026-01-20";

impl Api {
    async fn receivable(&self, amount: i64) -> Value {
        let income = self.category("Venda de grão").await;
        self.created(
            "/titles",
            json!({
                "kind": "receivable", "description": "Devolução da loja", "category_id": income,
                "partner_id": self.buyer,
                "installments": [{ "due_on": "2026-01-10", "amount": amount }]
            }),
        )
        .await
    }

    /// What a category has done in January.
    async fn january_of(&self, name: &str) -> i64 {
        let report = self
            .ok(
                Method::GET,
                "/finance/reports/categories?from=2026-01-01&to=2026-01-31",
                None,
            )
            .await;
        report["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|line| line["category_name"] == name)
            .map_or(0, |line| line["done"].as_i64().unwrap())
    }

    async fn employee(&self) -> Uuid {
        let id = Uuid::now_v7();
        self.partners.set(self.company_id, id, "Pessoa Exemplo");
        self.partners.set_types(
            self.company_id,
            id,
            &[shared_kernel::value_objects::PartnerType::Employee],
        );
        id
    }

    async fn debit_on(&self, bank: &Value) -> Value {
        self.created(
            "/cards",
            json!({
                "kind": "debit", "name": "Débito", "brand": "Bandeira Exemplo",
                "last_digits": "0000", "bank_account_id": bank["id"]
            }),
        )
        .await
    }

    /// The bodies of a lançamento, an input purchase and an employee payment paid with a card, in
    /// 3 installments on a credit one.
    async fn paid_with_a_card(&self, card: &Value, on: &str) -> [(&'static str, Value); 3] {
        let (account_id, installments) = match card["kind"].as_str() {
            Some("debit") => (&card["bank_account_id"], Value::Null),
            _ => (&card["credit"]["account_id"], json!(3)),
        };
        let paid = json!({
            "account_id": account_id, "card_id": card["id"],
            "installments": installments, "settled_on": on
        });
        [
            (
                "/transactions",
                self.expense(card, account_id, 3_000, on, &installments)
                    .await,
            ),
            (
                "/input-purchases",
                json!({
                    "supplier_id": self.supplier, "purchased_on": on,
                    "category_id": self.category("Energia").await,
                    "items": [{ "product_id": self.diesel, "quantity": 1_000, "cost": 6_000 }],
                    "paid_from": paid
                }),
            ),
            (
                "/employee-payments",
                json!({
                    "employee_id": self.employee().await, "kind": "advance",
                    "reference_month": "2026-01", "amount": 9_000,
                    "category_id": self.category("Salários").await, "paid_from": paid
                }),
            ),
        ]
    }

    async fn expense(
        &self,
        card: &Value,
        account_id: &Value,
        amount: i64,
        on: &str,
        installments: &Value,
    ) -> Value {
        json!({
            "account_id": account_id, "card_id": card["id"],
            "installments": installments, "direction": "out", "amount": amount,
            "occurred_on": on, "description": "Peça", "category_id": self.category("Energia").await
        })
    }

    async fn entry_of_transaction(&self, transaction: &Value) -> String {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM finance.card_entries WHERE transaction_id = $1",
        )
        .bind(id(transaction).parse::<Uuid>().unwrap())
        .fetch_one(&self.pool)
        .await
        .unwrap()
        .to_string()
    }
}

#[sqlx::test(migrations = false)]
async fn ac_27_a_receivable_on_a_credit_card_lowers_its_bill_and_is_one_income(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    api.bought(&card, 100_000, DAY, 1).await;
    let title = api.receivable(30_000).await;
    let banked = api.balance_of(&bank["id"]).await;
    let mut received = purchase(&title, &card, 30_000, DAY, 3);
    assert_eq!(
        api.error(Method::POST, "/settlements", Some(received.clone()))
            .await,
        refused("invalid")
    );
    received["installments"] = Value::Null;

    let saved = api.created("/settlements", received).await;

    assert_eq!(saved["card"]["id"], card["id"]);
    assert_eq!(api.bills(&card).await, due(&[("2026-02-05", 70_000)]));
    assert_eq!(api.balance_of(&bank["id"]).await, banked);
    assert_eq!(api.january_of("Venda de grão").await, 30_000);
    assert_eq!(api.january_of("Energia").await, 100_000);
    assert_eq!(api.count("expense_refunds").await, 0);
    let read = api.ok(Method::GET, &at("titles", &title), None).await;
    assert_eq!(read["data"]["installments"][0]["open"], 0);
    api.assert_the_bills_are_the_balance(&card).await;

    let entry = api.entry_of(&saved).await;
    assert_eq!(code(api.undone(&entry).await), not_found());
    api.ok(Method::DELETE, &at("settlements", &saved), reversal())
        .await;
    assert_eq!(api.bills(&card).await, due(&[("2026-02-05", 100_000)]));
    assert_eq!(api.january_of("Venda de grão").await, 0);
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn ac_27_a_receivable_on_a_debit_card_enters_its_bank_account(pool: PgPool) {
    let (api, bank, _) = with_card(&pool).await;
    let debit = api.debit_on(&bank).await;
    let title = api.receivable(30_000).await;
    let banked = api.balance_of(&bank["id"]).await;

    let received = |amount: i64, on: &str| {
        json!({
            "title_id": title["id"], "installment_number": 1, "account_id": bank["id"],
            "card_id": debit["id"], "amount": amount, "settled_on": on
        })
    };
    let saved = api.created("/settlements", received(30_000, DAY)).await;

    assert_eq!(saved["card"]["name"], "Débito");
    assert_eq!(api.balance_of(&bank["id"]).await, banked + 30_000);

    api.ok(Method::DELETE, &at("settlements", &saved), reversal())
        .await;
    let saved = api
        .created("/settlements", received(10_000, "2026-01-21"))
        .await;
    assert_eq!(saved["card"]["id"], debit["id"]);
    assert_eq!(api.balance_of(&bank["id"]).await, banked + 10_000);
    assert_eq!(api.january_of("Venda de grão").await, 10_000);

    api.ok(Method::DELETE, &at("settlements", &saved), reversal())
        .await;
    assert_eq!(api.balance_of(&bank["id"]).await, banked);
    let read = api.ok(Method::GET, &at("titles", &title), None).await;
    assert_eq!(read["data"]["installments"][0]["open"], 30_000);
}

#[sqlx::test(migrations = false)]
async fn ac_26_a_manual_entry_of_money_names_no_card(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let debit = api.debit_on(&bank).await;
    let income = api.category("Venda de grão").await;

    for (card, account_id) in [
        (&card, &card["credit"]["account_id"]),
        (&debit, &bank["id"]),
    ] {
        let body = json!({
            "account_id": account_id, "card_id": card["id"], "direction": "in", "amount": 100,
            "occurred_on": DAY, "description": "Entrada", "category_id": income
        });
        let (status, answer) = api.owner(Method::POST, "/transactions", Some(body)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer["error"]["field"], "card_id");
    }
    assert_eq!(api.count("transactions").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_debit_card_pays_only_from_the_account_it_debits_now(pool: PgPool) {
    let (api, bank, _) = with_card(&pool).await;
    let debit = api.debit_on(&bank).await;
    let cash = api
        .created(
            "/accounts",
            json!({
                "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01"
            }),
        )
        .await;

    for (uri, mut body) in api.paid_with_a_card(&debit, DAY).await {
        let paid = match body.get("paid_from") {
            Some(_) => &mut body["paid_from"],
            None => &mut body,
        };
        paid["account_id"] = cash["id"].clone();
        assert_eq!(
            api.error(Method::POST, uri, Some(body)).await,
            (StatusCode::CONFLICT, "card_account_changed".to_string()),
            "{uri}"
        );
    }
    assert_eq!(api.count("transactions").await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac_26_a_lancamento_on_a_credit_card_is_a_purchase_of_its_own(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let body = api
        .expense(&card, &card["credit"]["account_id"], 3_000, DAY, &json!(3))
        .await;

    let saved = api.created("/transactions", body).await;

    assert_eq!(saved["card"]["id"], card["id"]);
    assert_eq!(
        api.bills(&card).await,
        due(&[
            ("2026-02-05", 1_000),
            ("2026-03-05", 1_000),
            ("2026-04-05", 1_000)
        ])
    );
    assert_eq!(api.january_of("Energia").await, 3_000);
    assert_eq!(api.count("titles").await, 0);
    api.assert_the_bills_are_the_balance(&card).await;

    let entry = api.entry_of_transaction(&saved).await;
    assert_eq!(
        api.error(Method::DELETE, &at("transactions", &saved), reversal())
            .await,
        refused("transaction_on_card")
    );
    let refund = api.refund(&card, &entry, 500, "2026-01-21").await;
    assert_eq!(api.january_of("Energia").await, 2_500);
    assert_eq!(
        code(api.undone(&entry).await),
        refused("card_purchase_has_refund")
    );
    assert_eq!(code(api.undone(&id(&refund)).await), ok_code());
    assert_eq!(code(api.undone(&entry).await), ok_code());
    assert_eq!(api.january_of("Energia").await, 0);
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn ac_26_what_was_already_paid_on_a_credit_card_enters_its_bills(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let [_, purchase, payment] = api.paid_with_a_card(&card, DAY).await;

    let purchase = api.created(purchase.0, purchase.1).await;
    api.created(payment.0, payment.1).await;

    assert_eq!(purchase["title_status"], "settled");
    assert_eq!(
        api.bills(&card).await,
        due(&[
            ("2026-02-05", 5_000),
            ("2026-03-05", 5_000),
            ("2026-04-05", 5_000)
        ])
    );
    let lines = api.detail(&card, "2026-02-05").await["lines"].clone();
    let payroll: Vec<bool> = lines
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line["payroll"].as_bool().unwrap())
        .collect();
    assert_eq!(payroll.iter().filter(|payroll| **payroll).count(), 1);
    api.assert_the_bills_are_the_balance(&card).await;
}

#[sqlx::test(migrations = false)]
async fn ac_26_what_was_paid_on_a_debit_card_leaves_its_bank_account(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let debit = api.debit_on(&bank).await;
    let mut balance = api.balance_of(&bank["id"]).await;

    for ((uri, body), amount) in api
        .paid_with_a_card(&debit, DAY)
        .await
        .into_iter()
        .zip([3_000, 6_000, 9_000])
    {
        api.created(uri, body).await;
        balance -= amount;
        assert_eq!(api.balance_of(&bank["id"]).await, balance, "{uri}");
    }

    assert_eq!(api.count("transaction_cards").await, 3);
    assert_eq!(api.count("card_entries").await, 0);
}

#[sqlx::test(migrations = false)]
async fn every_way_to_pay_with_a_card_refuses_the_same_and_writes_nothing(pool: PgPool) {
    let (api, bank, card) = with_card(&pool).await;
    let on_card = &card["credit"]["account_id"];
    let conflict = (StatusCode::CONFLICT, "card_account_changed".to_string());
    for (uri, body) in api.paid_with_a_card(&card, DAY).await {
        let with = |field: &str, value: Value| {
            let mut body = body.clone();
            let paid = match body.get("paid_from") {
                Some(_) => &mut body["paid_from"],
                None => &mut body,
            };
            paid[field] = value;
            Some(body)
        };
        for (changed, expected) in [
            (with("card_id", json!(Uuid::now_v7())), not_found()),
            (with("card_id", Value::Null), refused("invalid")),
            (with("account_id", bank["id"].clone()), conflict.clone()),
            (with("installments", json!(100)), refused("invalid")),
        ] {
            assert_eq!(
                api.error(Method::POST, uri, changed).await,
                expected,
                "{uri}"
            );
        }
    }
    for (uri, body) in api.paid_with_a_card(&card, "2025-12-31").await {
        assert_eq!(
            api.error(Method::POST, uri, Some(body)).await,
            refused("card_before_start"),
            "{uri}"
        );
    }
    api.close(on_card, "2026-01-01", "bill").await;
    for (uri, body) in api.paid_with_a_card(&card, DAY).await {
        assert_eq!(
            api.error(Method::POST, uri, Some(body)).await,
            refused("period_closed"),
            "{uri}"
        );
    }
    let title = api.receivable(100).await;
    assert_eq!(
        api.error(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 100, DAY, 1))
        )
        .await,
        refused("period_closed")
    );
    assert_eq!(api.count("card_entries").await, 0);
    assert_eq!(api.count("transactions").await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_same_payment_with_a_card_sent_again_enters_the_bills_once(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    for (uri, body) in api.paid_with_a_card(&card, DAY).await {
        let key = Uuid::now_v7();
        for status in [StatusCode::CREATED, StatusCode::OK] {
            let (answered, answer) = api.keyed(None, uri, key, &body).await;
            assert_eq!(answered, status, "{uri} {answer}");
        }
    }
    assert_eq!(api.count("card_entries").await, 3);
}

#[sqlx::test(migrations = false)]
async fn who_records_a_lancamento_sees_the_bills_it_enters(pool: PgPool) {
    let (api, _, card) = with_card(&pool).await;
    let uri = format!(
        "{}/purchase-bills?amount=3000&settled_on={DAY}&installments=3",
        at("cards", &card)
    );

    for permission in [
        "transaction:create",
        "input_purchase:create",
        "employee_payment:create",
    ] {
        let (status, answer) = api.call(Some(&[permission]), Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{permission} {answer}");
        assert_eq!(answer["data"]["bills"].as_array().unwrap().len(), 3);
        assert_eq!(answer["data"]["bills"][0]["open_amount"], Value::Null);
    }
    let (status, _) = api
        .call(Some(&["account:read"]), Method::GET, &uri, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}
