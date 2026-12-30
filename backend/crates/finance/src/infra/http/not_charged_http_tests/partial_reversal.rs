use axum::http::StatusCode;
use chrono::Duration;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::{Http, audited};
use crate::application::repositories::traits::unit_of_work::Stored;
use crate::enterprise::value_objects::calendar::today;
use crate::infra::database::queries::find_category_expenses;
use crate::infra::database::repositories;

/// A fixation's receivable with a reversal of `parts` (installment, amount), written as 1-0c2 will.
async fn reversed_in_part(pool: &PgPool, amounts: &[i64], parts: &[(i16, i64)]) -> Http {
    let http = Http::new(pool, amounts).await;
    let (company_id, title_id, offset_id) = (http.kit.company_id, http.title.id(), Uuid::now_v7());
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.titles SET origin = 'fixation', origin_id = $2 WHERE id = $1")
        .bind(title_id)
        .bind(Uuid::now_v7())
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
         VALUES ($1, $2, $3, $4, now(), 'reversal', 'Fixação liberada', 'fixation_released')",
    )
    .bind(offset_id)
    .bind(company_id)
    .bind(parts.iter().map(|(_, amount)| amount).sum::<i64>())
    .bind(today())
    .execute(&mut *tx)
    .await
    .unwrap();
    for (number, amount) in parts {
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, offset_id)
             VALUES ($1, $2, $3, $4, $5, 0, 0, $6, now(), 'offset', $7)",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(title_id)
        .bind(number)
        .bind(amount)
        .bind(today())
        .bind(offset_id)
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE finance.installments SET settled = settled + $3
             WHERE title_id = $1 AND number = $2",
        )
        .bind(title_id)
        .bind(number)
        .bind(amount)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    http
}

impl Http {
    async fn receive(&self, installment_number: i16, amount: i64) {
        let account = self.kit.account(&format!("Caixa {amount}"), 0);
        let mut changes = audited();
        changes.accounts.push(Stored::New(account.clone()));
        assert!(
            repositories(&self.pool)
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        let (status, body) = self
            .call(
                self.kit.owner(),
                "/settlements",
                json!({
                    "title_id": self.title.id(),
                    "installment_number": installment_number,
                    "account_id": account.id(),
                    "amount": amount,
                    "settled_on": today().to_string(),
                })
                .to_string(),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    async fn detail(&self) -> Value {
        let (status, body) = self.get(self.kit.owner(), &self.title_uri()).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"].clone()
    }

    async fn filters_that_list_it(&self) -> Vec<&'static str> {
        let mut found = Vec::new();
        for status in ["open", "settled", "not_charged", "reversed"] {
            let (code, body) = self
                .get(self.kit.owner(), &format!("/titles?status={status}"))
                .await;
            assert_eq!(code, StatusCode::OK, "{body}");
            if !body["data"].as_array().unwrap().is_empty() {
                found.push(status);
            }
        }
        found
    }
}

/// Settled, not charged, reversed and open.
fn parts(data: &Value) -> (i64, i64, i64, i64) {
    let field = |name: &str| data[name].as_i64().unwrap();
    let parts = (
        field("settled_amount"),
        field("not_charged_amount"),
        field("reversed_amount"),
        field("open_amount"),
    );
    assert_eq!(parts.0 + parts.1 + parts.2 + parts.3, field("amount"));
    parts
}

#[sqlx::test(migrations = false)]
async fn the_reversed_part_is_neither_received_nor_not_charged_and_the_parts_add_up(pool: PgPool) {
    let http = reversed_in_part(&pool, &[600, 400], &[(1, 600), (2, 50)]).await;

    let unpaid = http.detail().await;
    let unpaid_filters = http.filters_that_list_it().await;
    http.receive(2, 200).await;
    let partial = http.detail().await;
    http.receive(2, 150).await;
    let closed = http.detail().await;

    assert_eq!(parts(&unpaid), (0, 0, 650, 350));
    assert_eq!(unpaid["status"], "open");
    assert_eq!(unpaid["installments"][0]["status"], "reversed");
    assert_eq!(unpaid["installments"][1]["status"], "open");
    assert_eq!(unpaid_filters, ["open"]);
    assert_eq!(parts(&partial), (200, 0, 650, 150));
    assert_eq!(partial["status"], "partial");
    let installment = &partial["installments"][1];
    assert_eq!(installment["settled"], 250);
    assert_eq!(installment["settled_money"], 200);
    assert_eq!(installment["not_charged"], 0);
    assert_eq!(installment["reversed"], 50);
    assert_eq!(installment["open"], 150);
    assert_eq!(parts(&closed), (350, 0, 650, 0));
    assert_eq!(closed["status"], "settled");
    assert_eq!(http.filters_that_list_it().await, ["settled"]);
}

#[sqlx::test(migrations = false)]
async fn a_title_closed_by_a_reversal_and_a_not_charged_keeps_both_apart(pool: PgPool) {
    let http = reversed_in_part(&pool, &[1_000], &[(1, 600)]).await;
    sqlx::query("UPDATE finance.titles SET origin = 'manual', origin_id = NULL WHERE id = $1")
        .bind(http.title.id())
        .execute(&pool)
        .await
        .unwrap();
    http.not_charge(&http.kit.owner(), 400).await;

    let data = http.detail().await;

    assert_eq!(parts(&data), (0, 400, 600, 0));
    assert_eq!(data["status"], "not_charged");
    assert_eq!(http.filters_that_list_it().await, ["not_charged"]);
}

#[sqlx::test(migrations = false)]
async fn a_title_reversed_part_by_part_to_the_end_is_estornado_and_never_settled(pool: PgPool) {
    let http = reversed_in_part(&pool, &[600, 400], &[(1, 600), (2, 400)]).await;

    let data = http.detail().await;

    assert_eq!(parts(&data), (0, 0, 1_000, 0));
    assert_eq!(data["status"], "reversed");
    assert_eq!(http.filters_that_list_it().await, ["reversed"]);
}

#[sqlx::test(migrations = false)]
async fn the_expected_amount_leaves_the_reversed_part_out_and_the_report_shows_it_once(
    pool: PgPool,
) {
    let http = reversed_in_part(&pool, &[600, 400], &[(1, 600), (2, 50)]).await;
    http.receive(2, 200).await;
    let (from, until) = (today(), today() + Duration::days(30));
    let category_id = http.title.category_id();

    let report = repositories(&pool)
        .categories
        .report(http.kit.company_id, from, until)
        .await
        .unwrap();
    let expected = find_category_expenses(&pool, http.kit.company_id, &[category_id], from, until)
        .await
        .unwrap();

    let line = report
        .iter()
        .find(|line| line.category_id == category_id)
        .unwrap();
    assert_eq!(
        (line.due, line.done, line.not_charged, line.reversed),
        (350, 200, 0, 650)
    );
    assert_eq!(expected.len(), 1);
    assert_eq!(expected[0].amount, 350);
}

#[sqlx::test(migrations = false)]
async fn a_shareholders_line_keeps_the_reversed_part_out_of_what_was_paid(pool: PgPool) {
    let http = reversed_in_part(&pool, &[600, 400], &[(1, 600), (2, 50)]).await;
    http.receive(2, 200).await;
    sqlx::query(
        "INSERT INTO finance.settings_shareholders (company_id, partner_id) VALUES ($1, $2)",
    )
    .bind(http.kit.company_id)
    .bind(http.kit.buyer)
    .execute(&pool)
    .await
    .unwrap();

    let position = repositories(&pool)
        .shareholders
        .position(http.kit.company_id, Some(http.kit.buyer), 500)
        .await
        .unwrap()
        .lines_of(http.kit.buyer);

    assert_eq!(position.open_receivables.total, 150);
    let line = &position.open_receivables.items[0];
    assert_eq!(
        (
            line.amount,
            line.settled_amount,
            line.reversed_amount,
            line.open_amount
        ),
        (1_000, 200, 650, 150)
    );
}
