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
                },
            )
            .await
            .map(|response| response.data.card.id().to_string())
    }

    async fn credit_card(&self, bank: &Value, card: NewCard<'_>) -> Value {
        let id = self.try_credit_card(bank, card).await.unwrap();
        self.ok(Method::GET, &format!("/cards/{id}"), None).await["data"].clone()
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
