use chrono::NaiveDate;

use super::*;
use crate::application::usecases::card::register::{
    OpeningDebt, RegisterCardRequest, RegisterCardUseCase, RegisterCredit,
};
use crate::enterprise::value_objects::calendar::{add_months, first_of_month, today};
use crate::infra::database::repositories;

fn date(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn at(resource: &str, record: &Value) -> String {
    format!("/{resource}/{}", id(record))
}

fn refused(code: &str) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, code.to_string())
}

struct NewCard<'a> {
    name: &'a str,
    controlled_from: &'a str,
    days: (i16, i16),
    opening: &'a [(&'a str, i64)],
}

impl Default for NewCard<'_> {
    fn default() -> Self {
        Self {
            name: "Cartão Exemplo",
            controlled_from: "2026-01-01",
            days: (25, 5),
            opening: &[],
        }
    }
}

impl Api {
    fn as_owner(&self) -> Actor {
        Actor::user(None, self.user_id, self.company_id, true, BTreeSet::new())
    }

    async fn paying_bank(&self) -> Value {
        self.created(
            "/accounts",
            json!({
                "name": "Banco Exemplo", "kind": "bank", "opening_balance": 1_000_000,
                "opening_on": "2026-01-01",
                "bank": { "bank_code": "001", "branch": "0001", "number": "0000-0" }
            }),
        )
        .await
    }

    /// The real use case, with the offer that the route keeps closed until C5.
    async fn try_credit_card(
        &self,
        bank: &Value,
        card: NewCard<'_>,
    ) -> Result<String, shared_kernel::UseCaseError> {
        RegisterCardUseCase::new(repositories(&self.pool))
            .offering_credit()
            .handle(
                &self.as_owner(),
                RegisterCardRequest {
                    kind: "credit".to_string(),
                    name: card.name.to_string(),
                    brand: "Bandeira Exemplo".to_string(),
                    last_digits: "0000".to_string(),
                    bank_account_id: id(bank).parse().unwrap(),
                    credit: Some(RegisterCredit {
                        closing_day: card.days.0,
                        due_day: card.days.1,
                        controlled_from: date(card.controlled_from),
                        limit: Some(500_000),
                        opening: card
                            .opening
                            .iter()
                            .map(|(month, amount)| OpeningDebt {
                                month: date(month),
                                amount: *amount,
                            })
                            .collect(),
                    }),
                    retry: None,
                },
            )
            .await
            .map(|response| response.data.card.id().to_string())
    }

    async fn credit_card(&self, bank: &Value, card: NewCard<'_>) -> Value {
        let id = self.try_credit_card(bank, card).await.unwrap();
        self.ok(Method::GET, &format!("/cards/{id}"), None).await["data"].clone()
    }

    async fn bill_to_pay(&self, amount: i64) -> Value {
        let category = self.category("Energia").await;
        self.created(
            "/titles",
            json!({
                "kind": "payable", "description": "Energia", "category_id": category,
                "installments": [{ "due_on": "2026-04-10", "amount": amount }]
            }),
        )
        .await
    }

    async fn bought(&self, card: &Value, amount: i64, on: &str, installments: i16) -> Value {
        let title = self.bill_to_pay(amount).await;
        self.created(
            "/settlements",
            purchase(&title, card, amount, on, installments),
        )
        .await
    }

    async fn bills(&self, card: &Value) -> Vec<(String, i64, i64)> {
        sqlx::query_as(
            "SELECT due_on::text, total, open_amount FROM finance.card_bill_figures($1)
             ORDER BY due_on",
        )
        .bind(id(card).parse::<Uuid>().unwrap())
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn balance_of(&self, account_id: &Value) -> i64 {
        self.ok(
            Method::GET,
            &format!("/accounts/{}", account_id.as_str().unwrap()),
            None,
        )
        .await["data"]["balance"]
            .as_i64()
            .unwrap()
    }

    async fn close(&self, account_id: &Value, month: &str, source: &str) {
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid(), now(), 0, 0, $4, 0)",
        )
        .bind(self.company_id)
        .bind(account_id.as_str().unwrap().parse::<Uuid>().unwrap())
        .bind(date(month))
        .bind(source)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn count(&self, table: &str) -> i64 {
        sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT count(*) FROM finance.{table} WHERE company_id = $1"
        )))
        .bind(self.company_id)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn purchase(title: &Value, card: &Value, amount: i64, on: &str, installments: i16) -> Value {
    json!({
        "title_id": title["id"], "installment_number": 1,
        "account_id": card["credit"]["account_id"], "card_id": card["id"],
        "amount": amount, "settled_on": on, "installments": installments
    })
}

fn due(bills: &[(&str, i64)]) -> Vec<(String, i64, i64)> {
    bills
        .iter()
        .map(|(due_on, amount)| (due_on.to_string(), *amount, *amount))
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_is_not_offered_by_the_route(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;

    let (status, body) = api
        .owner(
            Method::POST,
            "/cards",
            Some(json!({
                "kind": "credit", "name": "Cartão Exemplo", "brand": "Bandeira Exemplo",
                "last_digits": "0000", "bank_account_id": bank["id"],
                "credit": {
                    "closing_day": 25, "due_day": 5, "controlled_from": "2026-01-01",
                    "opening": [{ "month": "2026-01", "amount": 100 }]
                }
            })),
        )
        .await;

    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "invalid");
    assert_eq!(body["error"]["field"], "kind");
    assert_eq!(api.count("cards").await, 0);
    assert_eq!(api.count("credit_cards").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_opens_its_account_owing_the_starting_debt(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;

    let card = api
        .credit_card(
            &bank,
            NewCard {
                opening: &[("2026-01-01", 15_000), ("2026-02-01", 5_000)],
                ..NewCard::default()
            },
        )
        .await;

    let credit = &card["credit"];
    assert_eq!(card["kind"], "credit");
    assert_eq!(card["name"], "Cartão Exemplo");
    assert_eq!(
        (&credit["owed"], &credit["credit"], &credit["available"]),
        (&json!(20_000), &json!(0), &json!(480_000))
    );
    let account = api
        .ok(
            Method::GET,
            &format!("/accounts/{}", credit["account_id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(account["data"]["name"], "Cartão Exemplo");
    assert_eq!(account["data"]["balance"], -20_000);
    assert_eq!(account["data"]["has_bills"], true);
    let bills: Vec<(NaiveDate, NaiveDate, NaiveDate, i64)> = sqlx::query_as(
        "SELECT month, closes_on, due_on, open_amount FROM finance.card_bill_figures($1)",
    )
    .bind(id(&card).parse::<Uuid>().unwrap())
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        bills,
        [
            (
                date("2026-01-01"),
                date("2026-01-25"),
                date("2026-02-05"),
                15_000
            ),
            (
                date("2026-02-01"),
                date("2026-02-25"),
                date("2026-03-05"),
                5_000
            ),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_shares_no_name_and_its_starting_debt_is_checked(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    api.credit_card(&bank, NewCard::default()).await;

    let taken = api.try_credit_card(&bank, NewCard::default()).await;
    let twice = api
        .try_credit_card(
            &bank,
            NewCard {
                name: "Outro",
                opening: &[("2026-01-01", 1), ("2026-01-20", 1)],
                ..NewCard::default()
            },
        )
        .await;
    let nothing = api
        .try_credit_card(
            &bank,
            NewCard {
                name: "Outro",
                opening: &[("2026-01-01", 0)],
                ..NewCard::default()
            },
        )
        .await;
    let account = api
        .error(
            Method::POST,
            "/accounts",
            Some(json!({
                "name": "Cartão Exemplo", "kind": "cash", "opening_balance": 0,
                "opening_on": "2026-01-01"
            })),
        )
        .await;

    assert!(matches!(
        taken,
        Err(shared_kernel::UseCaseError::Conflict {
            code: "account_name_in_use",
            ..
        })
    ));
    for wrong in [twice, nothing] {
        assert!(matches!(
            wrong,
            Err(shared_kernel::UseCaseError::Domain(
                shared_kernel::DomainError::Invalid {
                    field: "opening",
                    ..
                }
            ))
        ));
    }
    assert_eq!(
        account,
        (StatusCode::CONFLICT, "account_name_in_use".to_string())
    );
    assert_eq!(api.count("cards").await, 1);
}

#[sqlx::test(migrations = false)]
async fn renaming_a_credit_card_renames_its_account_which_changes_only_by_the_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let account = format!(
        "/accounts/{}",
        card["credit"]["account_id"].as_str().unwrap()
    );

    let renamed = api
        .ok(
            Method::PATCH,
            &at("cards", &card),
            Some(json!({ "version": 0, "name": "Cartão do posto", "limit": null })),
        )
        .await;
    let read = api.ok(Method::GET, &account, None).await;

    assert_eq!(renamed["data"]["name"], "Cartão do posto");
    assert_eq!(renamed["data"]["credit"]["limit"], Value::Null);
    assert_eq!(renamed["data"]["version"], 1);
    assert_eq!(read["data"]["name"], "Cartão do posto");
    for (method, uri, body) in [
        (
            Method::PATCH,
            account.clone(),
            Some(json!({ "name": "Conta" })),
        ),
        (Method::DELETE, account.clone(), None),
        (Method::POST, format!("{account}/purge"), None),
    ] {
        assert_eq!(
            api.error(method.clone(), &uri, body).await,
            refused("card_has_bills"),
            "{method} {uri}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn new_days_re_date_only_the_bills_after_the_current_one(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let month = first_of_month(today());
    let months: Vec<String> = (0..4)
        .map(|after| add_months(month, after).to_string())
        .collect();
    let opening: Vec<(&str, i64)> = months.iter().map(|month| (month.as_str(), 100)).collect();
    let card = api
        .credit_card(
            &bank,
            NewCard {
                opening: &opening,
                ..NewCard::default()
            },
        )
        .await;
    let closings = async || {
        sqlx::query_scalar::<_, NaiveDate>(
            "SELECT closes_on FROM finance.card_bills WHERE company_id = $1 ORDER BY month",
        )
        .bind(api.company_id)
        .fetch_all(&pool)
        .await
        .unwrap()
    };
    let before = closings().await;
    let current = before
        .iter()
        .position(|closes_on| *closes_on > today())
        .unwrap();

    let changed = api
        .ok(
            Method::PATCH,
            &at("cards", &card),
            Some(json!({ "closing_day": 10, "due_day": 20 })),
        )
        .await;
    let after = closings().await;

    assert_eq!(changed["data"]["credit"]["closing_day"], 10);
    assert_eq!(after[..=current], before[..=current]);
    for (index, closes_on) in after.iter().enumerate().skip(current + 1) {
        assert_eq!(closes_on.to_string()[8..], *"10", "{index}");
    }
    let audit: Value = sqlx::query_scalar(
        "SELECT payload->'payload' FROM outbox.events
         WHERE event_type = 'ActionPerformed' ORDER BY id DESC LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        audit["after"]["bills"].as_array().unwrap().len(),
        3 - current
    );
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_leaves_only_with_nothing_owed(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let owing = api
        .credit_card(
            &bank,
            NewCard {
                opening: &[("2026-01-01", 1)],
                ..NewCard::default()
            },
        )
        .await;
    let settled = api
        .credit_card(
            &bank,
            NewCard {
                name: "Outro",
                ..NewCard::default()
            },
        )
        .await;

    assert_eq!(
        api.error(Method::DELETE, &at("cards", &owing), None).await,
        refused("card_has_balance")
    );
    let (removed, _) = api
        .owner(Method::DELETE, &at("cards", &settled), None)
        .await;

    assert_eq!(removed, StatusCode::NO_CONTENT);
    let accounts = api.ok(Method::GET, "/accounts", None).await;
    assert_eq!(accounts["data"].as_array().unwrap().len(), 2);
    let listed = api.ok(Method::GET, "/cards", None).await;
    assert_eq!(listed["data"], json!([owing]));
}

#[sqlx::test(migrations = false)]
async fn a_debit_card_has_no_days_and_no_limit(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let mut body = json!({
        "kind": "debit", "name": "Débito", "brand": "Bandeira Exemplo", "last_digits": "0000",
        "bank_account_id": bank["id"]
    });
    let card = api.created("/cards", body.clone()).await;
    body["name"] = json!("Outro");
    body["credit"] = json!({ "closing_day": 25, "due_day": 5, "controlled_from": "2026-01-01" });

    assert_eq!(card["credit"], Value::Null);
    assert_eq!(
        api.error(Method::POST, "/cards", Some(body)).await,
        refused("invalid")
    );
    for field in ["closing_day", "due_day", "limit"] {
        assert_eq!(
            api.error(
                Method::PATCH,
                &at("cards", &card),
                Some(json!({ field: 10 }))
            )
            .await,
            refused("invalid"),
            "{field}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn ac_10_a_purchase_in_3_installments_is_one_expense_and_three_bills(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let title = api.bill_to_pay(120_000).await;

    let paid = api
        .created(
            "/settlements",
            purchase(&title, &card, 120_000, "2026-01-20", 3),
        )
        .await;

    assert_eq!(
        paid["card"],
        json!({ "id": card["id"], "name": "Cartão Exemplo", "kind": "credit" })
    );
    let fell: Vec<(&Value, &Value, &Value)> = paid["bills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bill| (&bill["installment"], &bill["amount"], &bill["due_on"]))
        .collect();
    assert_eq!(
        fell,
        [
            (&json!(1), &json!(40_000), &json!("2026-02-05")),
            (&json!(2), &json!(40_000), &json!("2026-03-05")),
            (&json!(3), &json!(40_000), &json!("2026-04-05")),
        ]
    );
    assert_eq!(
        api.bills(&card).await,
        due(&[
            ("2026-02-05", 40_000),
            ("2026-03-05", 40_000),
            ("2026-04-05", 40_000)
        ])
    );
    let read = api.ok(Method::GET, &at("titles", &title), None).await;
    assert_eq!(read["data"]["status"], "settled");
    assert_eq!(api.balance_of(&bank["id"]).await, 1_000_000);
    assert_eq!(
        api.balance_of(&card["credit"]["account_id"]).await,
        -120_000
    );
    let listed = api.ok(Method::GET, "/transactions", None).await;
    let lines = listed["data"].as_array().unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["amount"], 120_000);
    assert_eq!(lines[0]["occurred_on"], "2026-01-20");
    assert_eq!(lines[0]["card"]["id"], card["id"]);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_pays_a_part_with_interest_beside_the_bank(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let title = api.bill_to_pay(100_000).await;
    let mut body = purchase(&title, &card, 60_000, "2026-01-20", 2);
    body["interest"] = json!(1_001);

    api.created("/settlements", body).await;
    let partial = api.ok(Method::GET, &at("titles", &title), None).await;
    api.created(
        "/settlements",
        json!({
            "title_id": title["id"], "installment_number": 1, "account_id": bank["id"],
            "amount": 40_000, "settled_on": "2026-01-22"
        }),
    )
    .await;
    let settled = api.ok(Method::GET, &at("titles", &title), None).await;

    assert_eq!(
        api.bills(&card).await,
        due(&[("2026-02-05", 30_501), ("2026-03-05", 30_500)])
    );
    assert_eq!(partial["data"]["status"], "partial");
    assert_eq!(settled["data"]["status"], "settled");
    assert_eq!(api.balance_of(&bank["id"]).await, 960_000);
}

#[sqlx::test(migrations = false)]
async fn a_purchase_is_never_edited_and_its_reversal_leaves_the_bills(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let paid = api.bought(&card, 9_000, "2026-01-20", 3).await;

    let (status, body) = api
        .owner(
            Method::PATCH,
            &at("settlements", &paid),
            Some(json!({ "amount": 8_000 })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"]["code"], "settlement_on_card");
    assert_eq!(
        body["error"]["message"],
        "Esta baixa foi feita no cartão e não pode ser editada. Estorne e registre de novo."
    );
    api.ok(Method::DELETE, &at("settlements", &paid), reversal())
        .await;

    assert!(
        api.bills(&card)
            .await
            .iter()
            .all(|(_, total, open)| (*total, *open) == (0, 0))
    );
    assert_eq!(api.count("card_installments").await, 3);
    assert_eq!(api.balance_of(&card["credit"]["account_id"]).await, 0);
    let title = api
        .ok(
            Method::GET,
            &format!("/titles/{}", paid["title_id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(title["data"]["status"], "open");
}

#[sqlx::test(migrations = false)]
async fn a_purchase_before_the_start_or_with_wrong_installments_is_refused(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                controlled_from: "2026-02-10",
                ..NewCard::default()
            },
        )
        .await;
    let debit = api
        .created(
            "/cards",
            json!({
                "kind": "debit", "name": "Débito", "brand": "Bandeira Exemplo",
                "last_digits": "0000", "bank_account_id": bank["id"]
            }),
        )
        .await;
    let title = api.bill_to_pay(100).await;

    let (status, early) = api
        .owner(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 100, "2026-02-09", 1)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(early["error"]["code"], "card_before_start");
    assert_eq!(
        early["error"]["message"],
        "Este cartão tem faturas a partir de 10/02/2026. Para acertar algo de antes, lance um encargo ou um reembolso na fatura."
    );
    for installments in [0, 100, 101] {
        let amount = if installments == 101 { 100 } else { 50 };
        assert_eq!(
            api.error(
                Method::POST,
                "/settlements",
                Some(purchase(&title, &card, amount, "2026-02-10", installments)),
            )
            .await,
            refused("invalid"),
            "{installments}"
        );
    }
    let mut with_debit = purchase(&title, &card, 100, "2026-02-10", 2);
    with_debit["card_id"] = debit["id"].clone();
    with_debit["account_id"] = bank["id"].clone();
    assert_eq!(
        api.error(Method::POST, "/settlements", Some(with_debit))
            .await,
        refused("invalid")
    );
    let mut other_account = purchase(&title, &card, 100, "2026-02-10", 2);
    other_account["account_id"] = bank["id"].clone();
    assert_eq!(
        api.error(Method::POST, "/settlements", Some(other_account))
            .await,
        (StatusCode::CONFLICT, "card_account_changed".to_string())
    );
    assert_eq!(api.count("card_entries").await, 0);
}

#[sqlx::test(migrations = false)]
async fn no_other_writer_puts_money_on_a_card_with_bills(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let on_card = &card["credit"]["account_id"];
    let payable = api.bill_to_pay(100).await;
    let category = api.category("Energia").await;
    let paid = api
        .created(
            "/settlements",
            json!({
                "title_id": api.bill_to_pay(100).await["id"], "installment_number": 1,
                "account_id": bank["id"], "amount": 100, "settled_on": "2026-01-20"
            }),
        )
        .await;
    let manual = api
        .created(
            "/transactions",
            json!({
                "account_id": bank["id"], "direction": "out", "amount": 100,
                "occurred_on": "2026-01-20", "description": "Taxa", "category_id": category
            }),
        )
        .await;
    let mut without_card = purchase(&payable, &card, 100, "2026-01-20", 1);
    without_card["card_id"] = Value::Null;
    without_card["installments"] = Value::Null;

    for (method, uri, body) in [
        (Method::POST, "/settlements".to_string(), without_card),
        (
            Method::PATCH,
            at("settlements", &paid),
            json!({ "account_id": on_card }),
        ),
        (
            Method::PATCH,
            at("settlements", &paid),
            json!({ "account_id": on_card, "card_id": card["id"] }),
        ),
        (
            Method::POST,
            "/transactions".to_string(),
            json!({
                "account_id": on_card, "direction": "out", "amount": 100,
                "occurred_on": "2026-01-20", "description": "Taxa", "category_id": category
            }),
        ),
        (
            Method::PATCH,
            at("transactions", &manual),
            json!({ "version": 0, "account_id": on_card }),
        ),
        (
            Method::POST,
            format!("/accounts/{}/transfer", id(&bank)),
            json!({
                "to_account_id": on_card, "amount": 100, "occurred_on": "2026-01-20",
                "description": "Pagamento"
            }),
        ),
    ] {
        assert_eq!(
            api.error(method.clone(), &uri, Some(body.clone())).await,
            refused("card_has_bills"),
            "{method} {uri} {body}"
        );
    }
    assert_eq!(api.balance_of(on_card).await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_closed_month_or_a_checked_bill_refuses_a_purchase_and_its_reversal(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let on_card = &card["credit"]["account_id"];
    let paid = api.bought(&card, 300, "2026-01-20", 1).await;
    let title = api.bill_to_pay(100).await;
    api.close(on_card, "2026-01-01", "counted").await;

    let (status, late) = api
        .owner(
            Method::POST,
            "/settlements",
            Some(purchase(&title, &card, 100, "2026-01-26", 1)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(late["error"]["code"], "period_closed");
    assert_eq!(
        late["error"]["message"],
        "O cartão Cartão Exemplo está fechado em 01/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir o cartão."
    );
    assert_eq!(
        api.error(Method::DELETE, &at("settlements", &paid), reversal())
            .await,
        refused("period_closed")
    );
    api.created(
        "/settlements",
        purchase(&title, &card, 100, "2026-02-01", 1),
    )
    .await;
    assert_eq!(api.count("card_entries").await, 2);
}

#[sqlx::test(migrations = false)]
async fn another_company_never_uses_the_card(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let mut other = super::api(&pool).await;
    other.company_id = Uuid::now_v7();
    let cash = other
        .created(
            "/accounts",
            json!({
                "name": "Caixa", "kind": "cash", "opening_balance": 0, "opening_on": "2026-01-01"
            }),
        )
        .await;
    let title = other.bill_to_pay(100).await;
    let mut body = purchase(&title, &card, 100, "2026-01-20", 1);
    body["account_id"] = cash["id"].clone();

    let missing = (StatusCode::NOT_FOUND, "not_found".to_string());
    assert_eq!(
        other.error(Method::POST, "/settlements", Some(body)).await,
        missing
    );
    assert_eq!(
        other.error(Method::GET, &at("cards", &card), None).await,
        missing
    );
}

#[sqlx::test(migrations = false)]
async fn purchases_at_the_same_time_all_enter_the_same_bills(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;

    tokio::join!(
        api.bought(&card, 300, "2026-01-20", 3),
        api.bought(&card, 600, "2026-01-21", 3),
        api.bought(&card, 900, "2026-01-22", 3),
    );

    assert_eq!(
        api.bills(&card).await,
        due(&[
            ("2026-02-05", 600),
            ("2026-03-05", 600),
            ("2026-04-05", 600)
        ])
    );
}

fn amounts(items: &[Value]) -> Vec<(&str, i64, i64, &str)> {
    items
        .iter()
        .map(|bill| {
            (
                bill["due_on"].as_str().unwrap(),
                bill["total"].as_i64().unwrap(),
                bill["open_amount"].as_i64().unwrap(),
                bill["state"].as_str().unwrap(),
            )
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn a_bill_shows_its_purchases_by_installment(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                opening: &[("2026-02-01", 5_000)],
                ..NewCard::default()
            },
        )
        .await;
    let paid = api.bought(&card, 9_000, "2026-01-20", 3).await;
    let gone = api.bought(&card, 700, "2026-01-26", 1).await;
    api.ok(Method::DELETE, &at("settlements", &gone), reversal())
        .await;

    let bills = api
        .ok(Method::GET, &format!("{}/bills", at("cards", &card)), None)
        .await;
    assert_eq!(bills["meta"]["total"], 3);
    assert_eq!(
        amounts(bills["data"].as_array().unwrap()),
        [
            ("2026-04-05", 3_000, 3_000, "overdue"),
            ("2026-03-05", 8_000, 8_000, "overdue"),
            ("2026-02-05", 3_000, 3_000, "overdue"),
        ]
    );
    let second = api
        .ok(
            Method::GET,
            &format!("{}/bills?page=2&per_page=1", at("cards", &card)),
            None,
        )
        .await;
    assert_eq!(second["data"], json!([bills["data"][1]]));

    let bill = api
        .ok(Method::GET, &at("card-bills", &bills["data"][1]), None)
        .await;
    assert_eq!(bill["data"]["bill"], bills["data"][1]);
    assert_eq!(bill["data"]["lines_restricted"], false);
    assert_eq!(bill["data"]["payments"], json!([]));
    let lines: Vec<Value> = bill["data"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            json!([
                line["kind"],
                line["description"],
                line["occurred_on"],
                line["installment"],
                line["installments"],
                line["amount"],
                line["settlement_id"],
                line["reversed"]
            ])
        })
        .collect();
    assert_eq!(
        lines,
        [
            json!(["opening", "Valor já devido", null, 1, 1, 5_000, null, false]),
            json!([
                "purchase",
                "Energia",
                "2026-01-20",
                2,
                3,
                3_000,
                paid["id"],
                false
            ]),
            json!([
                "purchase",
                "Energia",
                "2026-01-26",
                1,
                1,
                700,
                gone["id"],
                true
            ]),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_cash_forecast_counts_each_card_bill_once_on_its_due_date(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    let today = today().to_string();
    api.bought(&card, 700, "2026-01-20", 1).await;
    api.bought(&card, 6_000, &today, 2).await;
    let mut balance = 1_000_000;
    let expected: Vec<Value> = api
        .bills(&card)
        .await
        .into_iter()
        .filter(|(due_on, _, open)| *due_on >= today && *open > 0)
        .map(|(due_on, _, open)| {
            balance -= open;
            json!({
                "from": due_on, "to": due_on, "receivable": 0, "payable": open, "balance": balance
            })
        })
        .collect();
    let to = add_months(first_of_month(date(&today)), 4);

    let forecast = api
        .ok(
            Method::GET,
            &format!("/finance/cash-forecast?from={today}&to={to}&group=day"),
            None,
        )
        .await["data"]
        .clone();

    assert_eq!(expected.len(), 2);
    assert_eq!(forecast["lines"], json!(expected));
    assert_eq!(forecast["balance"], 1_000_000);
    assert_eq!(forecast["lowest_balance"], 994_000);
    assert_eq!(
        forecast["overdue"],
        json!({ "receivable": 0, "payable": 700 })
    );
}

#[sqlx::test(migrations = false)]
async fn contas_a_pagar_lists_titles_and_bills_in_one_order_with_one_total(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 6_000, "2026-01-20", 2).await;
    let gone = api.bought(&card, 700, "2026-05-01", 1).await;
    api.ok(Method::DELETE, &at("settlements", &gone), reversal())
        .await;
    let open = api.bill_to_pay(1_000).await;

    let all = api.ok(Method::GET, "/payables", None).await;
    let titles = api.ok(Method::GET, "/titles?kind=payable", None).await;
    let kinds: Vec<(&Value, &Value)> = all["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| (&item["type"], &item["bill"]["due_on"]))
        .collect();

    assert_eq!(
        kinds,
        [
            (&json!("card_bill"), &json!("2026-02-05")),
            (&json!("card_bill"), &json!("2026-03-05")),
            (&json!("title"), &Value::Null),
            (&json!("title"), &Value::Null),
            (&json!("title"), &Value::Null),
        ]
    );
    assert_eq!(all["data"][2]["title"]["id"], open["id"]);
    assert_eq!(all["data"][2]["bill"], Value::Null);
    assert_eq!(all["data"][0]["title"], Value::Null);
    assert_eq!(all["meta"]["total"], 5);
    assert_eq!(titles["meta"]["total"], 3);
    assert_eq!(
        all["meta"]["totals"],
        json!({
            "open_amount": titles["meta"]["totals"]["open_amount"].as_i64().unwrap() + 6_000,
            "overdue_amount": titles["meta"]["totals"]["overdue_amount"].as_i64().unwrap() + 6_000,
        })
    );
    let mut paged = Vec::new();
    for page in 1..=3 {
        let read = api
            .ok(
                Method::GET,
                &format!("/payables?per_page=2&page={page}"),
                None,
            )
            .await;
        assert_eq!(read["meta"]["totals"], all["meta"]["totals"]);
        paged.extend(read["data"].as_array().unwrap().clone());
    }
    assert_eq!(json!(paged), all["data"]);

    let category = open["category_id"].as_str().unwrap();
    for (query, bills, titles) in [
        ("status=open".to_string(), 2, 2),
        ("status=overdue".to_string(), 2, 2),
        ("status=settled".to_string(), 0, 1),
        ("status=not_charged".to_string(), 0, 0),
        ("from=2026-03-01&to=2026-03-31".to_string(), 1, 0),
        ("q=exemplo".to_string(), 2, 0),
        ("q=energia".to_string(), 0, 3),
        (format!("category_id={category}"), 0, 3),
        (format!("partner_id={category}"), 0, 0),
        ("origin=manual".to_string(), 0, 3),
        ("payroll=true".to_string(), 0, 0),
        ("payroll=false".to_string(), 2, 3),
        ("receipt=without".to_string(), 0, 1),
    ] {
        let read = api
            .ok(Method::GET, &format!("/payables?{query}"), None)
            .await;
        let found = read["data"].as_array().unwrap();
        let of = |kind: &str| found.iter().filter(|item| item["type"] == kind).count();
        assert_eq!((of("card_bill"), of("title")), (bills, titles), "{query}");
        assert_eq!(read["meta"]["total"], bills + titles, "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_bill_to_close_counts_the_credit_before_and_what_was_not_printed(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.bought(&card, 40_000, "2026-01-20", 1).await;
    api.bought(&card, 5_000, "2026-01-25", 1).await;
    api.bought(&card, 16_000, "2026-01-31", 2).await;
    let account = card["credit"]["account_id"].as_str().unwrap();
    let before = api.count("card_bills").await;

    let read = api
        .ok(
            Method::GET,
            &format!("/accounts/{account}/bill-to-close/2026-01"),
            None,
        )
        .await;
    let empty = api
        .ok(
            Method::GET,
            &format!("/accounts/{account}/bill-to-close/2026-06"),
            None,
        )
        .await;

    let data = &read["data"];
    assert_eq!(data["month"], "2026-01");
    assert_eq!(data["closes_on"], "2026-01-25");
    assert_eq!(
        (&data["total"], &data["credit_in"], &data["figure"]),
        (&json!(40_000), &json!(0), &json!(40_000))
    );
    assert_eq!(data["not_printed"].as_array().unwrap().len(), 2);
    assert_eq!(data["not_printed_total"], 13_000);
    assert_eq!(data["not_printed_due_on"], "2026-03-05");
    assert_eq!(
        empty["data"],
        json!({
            "month": "2026-06", "closes_on": "2026-06-25", "total": 0, "credit_in": 0,
            "figure": 0, "not_printed": [], "not_printed_total": 0, "not_printed_due_on": null
        })
    );
    assert_eq!(api.count("card_bills").await, before);
    assert_eq!(
        api.error(
            Method::GET,
            &format!("/accounts/{}/bill-to-close/2026-01", id(&bank)),
            None
        )
        .await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn ac_41_the_debt_of_the_cards_counts_once_in_every_total(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let owing = api.credit_card(&bank, NewCard::default()).await;
    api.credit_card(
        &bank,
        NewCard {
            name: "Outro",
            opening: &[("2026-01-01", 7_000)],
            ..NewCard::default()
        },
    )
    .await;
    api.created(
        "/accounts",
        json!({
            "name": "Cartão antigo", "kind": "card", "opening_balance": -20_000,
            "opening_on": "2026-01-01"
        }),
    )
    .await;
    api.bought(&owing, 120_000, "2026-01-20", 1).await;

    let accounts = api.ok(Method::GET, "/accounts?per_page=1", None).await;
    assert_eq!(
        accounts["meta"]["totals"],
        json!({ "balance": 980_000, "cards_owed": 127_000 })
    );
    let capacity = api
        .ok(Method::GET, "/finance/reports/receiving-capacity", None)
        .await;
    assert_eq!(
        (
            &capacity["data"]["cash_in_accounts"],
            &capacity["data"]["cash_on_cards"],
            &capacity["data"]["cash"]
        ),
        (&json!(1_000_000), &json!(147_000), &json!(853_000))
    );
    let mut conn = pool.acquire().await.unwrap();
    let own = owing["credit"]["account_id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let total = crate::find_account_balance_total(&mut conn, api.company_id, None)
        .await
        .unwrap();
    let named = crate::find_account_balance_total(&mut conn, api.company_id, Some(own))
        .await
        .unwrap();
    let owed = crate::find_cards_owed_total(&mut conn, api.company_id)
        .await
        .unwrap();
    let payable = crate::find_title_totals(&mut conn, api.company_id, None, today())
        .await
        .unwrap()
        .payable;
    assert_eq!(
        (total, named, owed),
        (
            Ok(980_000),
            Err(crate::AccountProblem::CardHasBills),
            127_000
        )
    );
    assert_eq!(
        (payable.open_amount, payable.overdue_amount),
        (127_000, 127_000)
    );
    let until =
        crate::find_title_totals(&mut conn, api.company_id, Some(date("2026-01-31")), today())
            .await
            .unwrap();
    assert_eq!(until.payable.open_amount, 0);
    let names: Vec<String> = crate::find_account_names(&pool, api.company_id)
        .await
        .unwrap()
        .into_iter()
        .map(|account| account.name)
        .collect();
    assert_eq!(names, ["Banco Exemplo", "Cartão antigo"]);

    let charted = crate::find_account_balances(&mut conn, api.company_id)
        .await
        .unwrap();
    assert_eq!(
        charted.iter().map(|account| account.balance).sum::<i64>(),
        980_000
    );
    let (from, next) = (date("2026-01-01"), date("2026-02-01"));
    let months = crate::find_account_months(&mut conn, api.company_id, None, from, next)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(months.months[0].balance, Some(980_000));
    assert_eq!(
        crate::find_account_months(&mut conn, api.company_id, Some(own), from, next)
            .await
            .unwrap(),
        Err(crate::AccountProblem::CardHasBills)
    );
    let due = crate::find_open_by_due(&mut conn, api.company_id, from, date("2027-01-01"))
        .await
        .unwrap()
        .payable;
    assert_eq!(due.by_month.values().sum::<i64>() + due.later, 127_000);
}

#[sqlx::test(migrations = false)]
async fn the_bills_need_their_permission_and_stay_in_their_company(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api
        .credit_card(
            &bank,
            NewCard {
                opening: &[("2026-01-01", 100)],
                ..NewCard::default()
            },
        )
        .await;
    let account = card["credit"]["account_id"].as_str().unwrap();
    let bills = format!("{}/bills", at("cards", &card));
    let listed = api.ok(Method::GET, &bills, None).await;
    let bill = at("card-bills", &listed["data"][0]);
    let to_close = format!("/accounts/{account}/bill-to-close/2026-01");
    let forbidden = (StatusCode::FORBIDDEN, "forbidden".to_string());

    for uri in [&bills, &bill, &"/payables".to_string(), &to_close] {
        let (status, body) = api
            .call(Some(&["account:read"]), Method::GET, uri, None)
            .await;
        assert_eq!(
            (status, body["error"]["code"].as_str().unwrap().to_string()),
            forbidden,
            "{uri}"
        );
    }
    let (status, _) = api
        .call(Some(&["title:read"]), Method::GET, &bill, None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let mut other = super::api(&pool).await;
    other.company_id = Uuid::now_v7();
    for uri in [&bills, &bill, &to_close] {
        assert_eq!(
            other.error(Method::GET, uri, None).await,
            (StatusCode::NOT_FOUND, "not_found".to_string()),
            "{uri}"
        );
    }
    let none = other.ok(Method::GET, "/payables", None).await;
    assert_eq!(none["meta"]["total"], 0);
}

#[path = "card_payment_tests.rs"]
mod payments;

#[sqlx::test(migrations = false)]
async fn a_card_whose_account_has_closed_months_needs_the_owner_to_confirm(pool: PgPool) {
    let api = api(&pool).await;
    let bank = api.paying_bank().await;
    let card = api.credit_card(&bank, NewCard::default()).await;
    api.close(&card["credit"]["account_id"], "2026-01-01", "counted")
        .await;

    assert_eq!(
        api.error(Method::DELETE, &at("cards", &card), None).await,
        refused("account_has_closed_months")
    );
    let (removed, _) = api
        .owner(
            Method::DELETE,
            &format!("{}?confirm_closed_months=true", at("cards", &card)),
            None,
        )
        .await;

    assert_eq!(removed, StatusCode::NO_CONTENT);
}
