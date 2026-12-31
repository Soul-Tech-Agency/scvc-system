//! ADR 0053 D10: the payment with a credit card another company offered, and its reversal.
use chrono::Duration;

use super::*;
use crate::application::usecases::card::register::{
    OpeningDebt, RegisterCardRequest, RegisterCardUseCase, RegisterCredit,
};
use crate::application::usecases::fixtures::unique_name;
use crate::enterprise::value_objects::calendar::{AFTER_TODAY, today};

mod payroll;

const NOT_NOW: &str =
    "Este cartão não pode ser usado agora. Fale com um dono da Fazenda São Carlos.";
const NOT_REVERSED_NOW: &str =
    "Este pagamento não pode ser estornado agora. Fale com um dono da Fazenda São Carlos.";

pub(super) struct Card {
    pub(super) id: Uuid,
    pub(super) account_id: Uuid,
    bank: Value,
}

impl Api {
    /// A credit card of A offered to B.
    async fn offered_card(&self) -> Card {
        let card = self.credit_card(self.farm).await;
        self.offer(card.account_id).await;
        card
    }

    /// A credit card that closes on the 25th, due on the 5th.
    pub(super) async fn credit_card(&self, company_id: Uuid) -> Card {
        let (status, bank) = self
            .finance(
                company_id,
                Method::POST,
                "/accounts",
                Some(json!({
                    "name": "Banco Exemplo", "kind": "bank", "opening_balance": 1_000_000,
                    "opening_on": "2026-01-01",
                    "bank": { "bank_code": "001", "branch": "0001", "number": "0000-0" }
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{bank}");
        let bank = bank["data"].clone();
        let card = RegisterCardUseCase::new(repositories(&self.pool))
            .offering_credit()
            .handle(
                &self.actor(company_id, Who::Owner),
                RegisterCardRequest {
                    kind: "credit".to_string(),
                    name: "Cartão Exemplo".to_string(),
                    brand: "Bandeira Exemplo".to_string(),
                    last_digits: "0000".to_string(),
                    bank_account_id: id(&bank["id"]),
                    credit: Some(RegisterCredit {
                        closing_day: 25,
                        due_day: 5,
                        controlled_from: date("2026-01-10"),
                        limit: None,
                        opening: Vec::<OpeningDebt>::new(),
                    }),
                    retry: None,
                },
            )
            .await
            .unwrap()
            .data;
        Card {
            id: card.card.id(),
            account_id: card.credit.unwrap().card.account_id(),
            bank,
        }
    }

    async fn buy(&self, card: &Card, amount: i64, on: &str, installments: i16) -> Value {
        let title = self.payable(amount).await;
        let (status, body) = self
            .pay_as(PAYER, purchase(title, card, amount, on, installments))
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["data"].clone()
    }

    async fn seen_by_b(&self, payment: &Value) -> Value {
        let uri = format!("/intercompany-payments/{}", id(&payment["id"]));
        let (status, body) = self
            .call(self.grain, Who::Owner, Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body
    }

    async fn bills(&self, card: &Card) -> Vec<(String, i64)> {
        sqlx::query_as(
            "SELECT due_on::text, open_amount FROM finance.card_bill_figures($1) ORDER BY due_on",
        )
        .bind(card.id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// The open amounts of the bills are what the card's account owes (ADR 0053 D11).
    async fn owes(&self, card: &Card, expected: i64) {
        let open: i64 = self.bills(card).await.iter().map(|(_, open)| open).sum();
        assert_eq!(
            (open, -self.balance(card.account_id).await),
            (expected, expected)
        );
    }

    async fn close_card(&self, card: &Card, month: &str, source: &str) {
        sqlx::query(
            "INSERT INTO finance.account_period_closes
               (id, company_id, account_id, month, closed_by, closed_at, system_balance,
                compared_balance, compared_source, matched_lines)
             VALUES (gen_random_uuid(), $1, $2, $3, gen_random_uuid(), now(), 0, 0, $4, 0)",
        )
        .bind(self.farm)
        .bind(card.account_id)
        .bind(date(month))
        .bind(source)
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

fn purchase(title: Uuid, card: &Card, amount: i64, on: &str, installments: i16) -> Value {
    json!({
        "title_id": title, "installment_number": 1, "account_id": card.account_id,
        "amount": amount, "settled_on": on, "installments": installments
    })
}

/// The one refusal of A's card: its text, and no month, scope or account.
fn assert_unavailable(refused: &(StatusCode, Value), text: &str) {
    let (status, body) = refused;
    assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(body), "card_unavailable_in_other_company");
    assert_eq!(body["error"]["message"], text);
    for field in ["month", "scope", "account_id", "field"] {
        assert!(body["error"][field].is_null(), "{field}: {body}");
    }
}

#[sqlx::test(migrations = false)]
async fn ac_34_a_purchase_in_3_installments_fills_a_s_bills_and_leaves_one_debt(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;

    let payment = api.buy(&card, 120_000, "2026-01-20", 3).await;

    assert_eq!(
        api.bills(&card).await,
        [
            ("2026-02-05".to_string(), 40_000),
            ("2026-03-05".to_string(), 40_000),
            ("2026-04-05".to_string(), 40_000)
        ]
    );
    api.owes(&card, 120_000).await;
    assert_eq!(payment["account_name"], "Cartão Exemplo");
    let text = payment.to_string();
    for hidden in ["2026-02-05", "0000\"", "Bandeira", &card.id.to_string()] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    let debts: Vec<(Uuid, String, i64, String)> = sqlx::query_as(
        "SELECT t.company_id, t.kind, i.amount, i.due_on::text
         FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
         WHERE t.origin IN ('intercompany_receivable', 'intercompany_payable') ORDER BY t.kind",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let on = "2026-01-20".to_string();
    assert_eq!(
        debts,
        [
            (api.grain, "payable".to_string(), 120_000, on.clone()),
            (api.farm, "receivable".to_string(), 120_000, on)
        ]
    );
    let bill: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.card_bills WHERE card_id = $1 AND due_on = '2026-02-05'",
    )
    .bind(card.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let line = api.read(api.farm, &format!("/card-bills/{bill}")).await["data"]["lines"][0].clone();
    assert_eq!(line["description"], "Peças do secador");
    assert_eq!(line["intercompany"]["company_name"], "Cerealista Pioneiro");
    assert_eq!(line["intercompany"]["payment_id"], payment["id"]);
    assert!(line["title_id"].is_null() && line["settlement_id"].is_null());
}

#[sqlx::test(migrations = false)]
async fn b_learns_only_that_the_offered_account_takes_installments(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;

    let (status, offered) = api
        .call(api.grain, PAYER, Method::GET, "/offered-accounts", None)
        .await;

    assert_eq!(status, StatusCode::OK, "{offered}");
    assert_eq!(
        offered["data"],
        json!([
            { "account_id": card.account_id, "account_name": "Cartão Exemplo",
              "company_name": "Fazenda São Carlos", "credit_card": true },
            { "account_id": api.card, "account_name": "Cartão SCVC",
              "company_name": "Fazenda São Carlos", "credit_card": false }
        ])
    );
}

#[sqlx::test(migrations = false)]
async fn installments_are_refused_out_of_a_credit_card_and_out_of_range(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(50).await;
    let before = api.rows().await;
    let mut on_an_account = purchase(title, &card, 50, "2026-01-20", 2);
    on_an_account["account_id"] = json!(api.card);

    for body in [
        on_an_account,
        purchase(title, &card, 50, "2026-01-20", 0),
        purchase(title, &card, 50, "2026-01-20", 51),
    ] {
        let (status, refused) = api.pay_as(PAYER, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(refused["error"]["field"], "installments", "{refused}");
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn ac_36_every_refusal_of_the_card_reads_the_same_to_b(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let before = api.rows().await;

    let too_early = purchase(title, &card, 9_000, "2026-01-05", 1);
    assert_unavailable(&api.pay_as(PAYER, too_early).await, NOT_NOW);

    api.close_card(&card, "2026-01-01", "counted").await;
    let closed = purchase(title, &card, 9_000, "2026-01-20", 1);
    assert_unavailable(&api.pay_as(PAYER, closed).await, NOT_NOW);

    api.close_card(&card, "2026-03-01", "bill").await;
    let checked = purchase(title, &card, 9_000, "2026-02-20", 2);
    assert_unavailable(&api.pay_as(PAYER, checked).await, NOT_NOW);

    let too_much = purchase(title, &card, 9_001, "2026-01-20", 1);
    let (_, own) = api.pay_as(PAYER, too_much).await;
    assert_eq!(code(&own), "settlement_exceeds_installment");
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn either_side_reverses_the_purchase_and_the_bills_owe_nothing(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;

    for (company_id, who) in [(api.grain, REVERSER), (api.farm, Who::Owner)] {
        let payment = api.buy(&card, 9_000, "2026-01-20", 2).await;
        api.owes(&card, 9_000).await;

        let (status, body) = api.reverse(company_id, who, &payment["id"]).await;

        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        api.owes(&card, 0).await;
    }
    let live = "SELECT count(*) FROM finance.card_entries WHERE reversed_at IS NULL";
    assert_eq!(api.scalar(live).await, 0);
    assert_eq!(api.rows().await.live_titles, 2);
}

#[sqlx::test(migrations = false)]
async fn a_bill_with_a_payment_keeps_the_purchase_and_only_a_learns_why(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let bill: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE card_id = $1")
        .bind(card.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, paid) = api
        .finance(
            api.farm,
            Method::POST,
            &format!("/card-bills/{bill}/payments"),
            Some(json!({
                "account_id": card.bank["id"], "amount": 9_000, "expected_open_amount": 9_000,
                "paid_on": "2026-02-05"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    let before = api.rows().await;

    let to_b = api.reverse(api.grain, REVERSER, &payment["id"]).await;
    let (_, to_a) = api.reverse(api.farm, Who::Owner, &payment["id"]).await;

    assert_unavailable(&to_b, NOT_REVERSED_NOW);
    assert_eq!(code(&to_a), "card_bill_has_payment");
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn the_payment_keeps_whether_the_title_was_payroll(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    api.buy(&card, 100, "2026-01-20", 1).await;
    let title = api.payable(200).await;
    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1)",
    )
    .bind(title)
    .execute(&pool)
    .await
    .unwrap();
    let (status, body) = api
        .pay_as(PAYER, purchase(title, &card, 200, "2026-01-20", 1))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    let marks: Vec<(i64, Option<bool>)> = sqlx::query_as(
        "SELECT net_amount, payroll FROM finance.intercompany_payments ORDER BY net_amount",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(marks, [(100, Some(false)), (200, Some(true))]);
}

#[sqlx::test(migrations = false)]
async fn ac_36_b_s_closed_month_refuses_the_card_and_is_read_before_a_s(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let title = api.payable(9_000).await;
    sqlx::query(
        "INSERT INTO finance.month_closes (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, '2026-01-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(api.grain)
    .execute(&pool)
    .await
    .unwrap();
    api.close_card(&card, "2026-01-01", "counted").await;
    let before = api.rows().await;

    let paid = purchase(title, &card, 9_000, "2026-01-20", 1);
    for (status, body) in [
        api.pay_as(PAYER, paid).await,
        api.reverse(api.grain, REVERSER, &payment["id"]).await,
        api.reverse(api.farm, Who::Owner, &payment["id"]).await,
    ] {
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(code(&body), "period_closed");
        assert_eq!(
            body["error"]["message"],
            "O mês 01/2026 está fechado na empresa Cerealista Pioneiro. Lançamentos entre empresas precisam do mês aberto nas duas."
        );
    }
    assert_eq!(api.rows().await, before);

    let mut with_an_account = purchase(title, &card, 9_000, "2026-01-20", 1);
    with_an_account["account_id"] = json!(api.card);
    with_an_account["installments"] = Value::Null;
    let (status, body) = api.pay_as(PAYER, with_an_account).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "period_closed");
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_card_payment_made_before_a_reimbursement_mark_is_not_reversed(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (status, body) = api
        .pay_as(PAYER, purchase(title, &card, 4_000, "2026-01-20", 1))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    sqlx::query(
        "INSERT INTO finance.title_reimbursements
           (id, company_id, title_id, installment_number, partner_id, paid_on,
            created_at)
         VALUES (gen_random_uuid(), $1, $2, 1, gen_random_uuid(), '2026-01-20', now())",
    )
    .bind(api.grain)
    .bind(title)
    .execute(&pool)
    .await
    .unwrap();

    for (company, who) in [(api.grain, REVERSER), (api.farm, Who::Owner)] {
        let (status, body) = api.reverse(company, who, &body["data"]["id"]).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(code(&body), "installment_marked_for_reimbursement");
    }
    api.owes(&card, 4_000).await;
}

const NOT_REFUNDED_NOW: &str =
    "Este reembolso não pode ser lançado agora. Fale com um dono da Fazenda São Carlos.";
const REFUND_NOT_UNDONE_NOW: &str =
    "Este reembolso não pode ser estornado agora. Fale com um dono da Fazenda São Carlos.";

impl Api {
    async fn refund_with(
        &self,
        company_id: Uuid,
        who: Who<'_>,
        payment: &Value,
        body: Value,
        key: Option<Uuid>,
    ) -> (StatusCode, Value) {
        let actor = self.actor(company_id, who);
        let mut request = Request::builder()
            .method(Method::POST)
            .uri(format!(
                "/intercompany-payments/{}/refunds",
                id(&payment["id"])
            ))
            .header("content-type", "application/json");
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let mut request = request.body(Body::from(body.to_string())).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = self.sharing.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    async fn refund(
        &self,
        company_id: Uuid,
        who: Who<'_>,
        payment: &Value,
        amount: i64,
        on: &str,
    ) -> (StatusCode, Value) {
        let body = json!({ "amount": amount, "refunded_on": on });
        self.refund_with(company_id, who, payment, body, Some(Uuid::now_v7()))
            .await
    }

    async fn undo_refund(
        &self,
        company_id: Uuid,
        who: Who<'_>,
        refund: &Value,
    ) -> (StatusCode, Value) {
        let uri = format!("/intercompany-refunds/{}", id(&refund["data"]["id"]));
        self.call(company_id, who, Method::DELETE, &uri, None).await
    }

    /// What is open of each live title between the two companies: (company, origin, open).
    async fn debts(&self) -> Vec<(Uuid, String, i64)> {
        sqlx::query_as(
            "SELECT t.company_id, t.origin,
                    (SUM(i.amount) - COALESCE((
                       SELECT SUM(s.amount) FROM finance.settlements s
                       WHERE s.title_id = t.id AND s.deleted_at IS NULL), 0))::bigint
             FROM finance.titles t JOIN finance.installments i ON i.title_id = t.id
             WHERE t.origin LIKE 'intercompany%' AND t.deleted_at IS NULL
             GROUP BY t.id ORDER BY t.origin",
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    fn owed(&self, payment: i64, refund: Option<i64>) -> Vec<(Uuid, String, i64)> {
        let mut debts = vec![
            (self.grain, "intercompany_payable".to_string(), payment),
            (self.farm, "intercompany_receivable".to_string(), payment),
        ];
        if let Some(refund) = refund {
            debts.push((self.farm, "intercompany_refund_payable".to_string(), refund));
            debts.push((
                self.grain,
                "intercompany_refund_receivable".to_string(),
                refund,
            ));
        }
        debts
    }

    /// Settles part of a live title between the companies, on its own company's account.
    async fn settle(&self, company_id: Uuid, origin: &str, amount: i64) {
        let title: Uuid = sqlx::query_scalar(
            "SELECT id FROM finance.titles
             WHERE company_id = $1 AND origin = $2 AND deleted_at IS NULL",
        )
        .bind(company_id)
        .bind(origin)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let account = self
            .account(company_id, &unique_name("Conta"), "2026-01-01")
            .await;
        let (status, body) = self
            .finance(
                company_id,
                Method::POST,
                "/settlements",
                Some(json!({
                    "title_id": title, "installment_number": 1, "account_id": account,
                    "amount": amount, "settled_on": "2026-02-01"
                })),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }

    async fn settle_the_debt(&self, amount: i64) {
        self.settle(self.grain, "intercompany_payable", amount)
            .await;
        self.settle(self.farm, "intercompany_receivable", amount)
            .await;
    }

    async fn refund_description(&self) -> String {
        sqlx::query_scalar(
            "SELECT description FROM finance.transactions
             WHERE direction = 'in' AND origin = 'intercompany' AND deleted_at IS NULL",
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn refunded_expense(&self) -> i64 {
        self.scalar(
            "SELECT COALESCE(SUM(amount), 0)::bigint FROM finance.expense_refunds
             WHERE origin = 'settlement' AND reversed_at IS NULL",
        )
        .await
    }

    async fn close_b(&self, month: &str) {
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
        )
        .bind(self.grain)
        .bind(date(month))
        .execute(&self.pool)
        .await
        .unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn ac_36b_a_refund_lowers_the_card_the_debt_and_b_s_expense_and_goes_back(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 120_000, "2026-01-20", 3).await;

    for (company_id, records, undoes) in [
        (api.grain, PAYER, REVERSER),
        (api.farm, Who::Owner, Who::Owner),
    ] {
        let (status, refund) = api
            .refund(company_id, records, &payment, 10_000, "2026-02-10")
            .await;

        assert_eq!(status, StatusCode::CREATED, "{refund}");
        assert_eq!(refund["data"]["reduced_amount"], 10_000);
        assert_eq!(
            api.bills(&card).await,
            [
                ("2026-02-05".to_string(), 40_000),
                ("2026-03-05".to_string(), 30_000),
                ("2026-04-05".to_string(), 40_000)
            ]
        );
        api.owes(&card, 110_000).await;
        assert_eq!(api.debts().await, api.owed(110_000, None));
        assert_eq!(api.refunded_expense().await, 10_000);
        assert_eq!(
            api.refund_description().await,
            "Reembolso da Cerealista Pioneiro: Peças do secador"
        );
        let uri = format!("/intercompany-payments/{}", id(&payment["id"]));
        for side in [api.grain, api.farm] {
            let (_, shown) = api.call(side, Who::Owner, Method::GET, &uri, None).await;
            let refunds = shown["data"]["refunds"].as_array().unwrap();
            assert_eq!(refunds.len(), 1);
            for field in [
                "id",
                "payment_id",
                "amount",
                "reduced_amount",
                "owed_amount",
                "refunded_on",
            ] {
                assert_eq!(refunds[0][field], refund["data"][field], "{field}");
            }
        }

        let (status, body) = api.undo_refund(company_id, undoes, &refund).await;

        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        api.owes(&card, 120_000).await;
        assert_eq!(api.debts().await, api.owed(120_000, None));
        assert_eq!(api.refunded_expense().await, 0);
        let (status, _) = api.undo_refund(company_id, undoes, &refund).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}

#[sqlx::test(migrations = false)]
async fn ac_36b_what_the_debt_does_not_cover_becomes_owed_by_a(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 120_000, "2026-01-20", 1).await;
    api.settle_the_debt(117_000).await;

    let (status, partial) = api
        .refund(api.grain, PAYER, &payment, 10_000, "2026-02-10")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{partial}");
    assert_eq!(partial["data"]["reduced_amount"], 3_000);
    assert_eq!(partial["data"]["owed_amount"], 7_000);
    assert_eq!(api.debts().await, api.owed(0, Some(7_000)));

    let (status, body) = api.undo_refund(api.grain, REVERSER, &partial).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(api.debts().await, api.owed(3_000, None));

    api.settle_the_debt(3_000).await;
    let (status, whole) = api
        .refund(api.farm, Who::Owner, &payment, 10_000, "2026-02-10")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{whole}");
    assert_eq!(whole["data"]["reduced_amount"], 0);
    assert_eq!(api.debts().await, api.owed(0, Some(10_000)));
    for (company_id, kind, other) in [
        (api.grain, "receivable", "Fazenda São Carlos"),
        (api.farm, "payable", "Cerealista Pioneiro"),
    ] {
        let uri = format!("/titles?origin=intercompany_refund_{kind}");
        let titles = api.read(company_id, &uri).await;
        assert_eq!(titles["data"][0]["counterpart_company_name"], other);
        assert_eq!(titles["data"][0]["amount"], 10_000);
        let exported = super::export::rows(&pool, company_id, "financeiro/titulos.csv").await;
        let row = super::export::row(&exported, id(&titles["data"][0]["id"]));
        assert_eq!(row["Companhia"], other);
    }

    api.settle(api.farm, "intercompany_refund_payable", 1_000)
        .await;
    for (company_id, who) in [(api.grain, REVERSER), (api.farm, Who::Owner)] {
        let (_, body) = api.undo_refund(company_id, who, &whole).await;
        assert_eq!(code(&body), "intercompany_title_has_settlements", "{body}");
    }
}

#[sqlx::test(migrations = false)]
async fn refunds_stop_at_the_purchase_and_hold_it_and_its_parts(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let (status, first) = api
        .refund(api.grain, PAYER, &payment, 5_000, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let before = api.rows().await;

    let (_, over) = api
        .refund(api.farm, Who::Owner, &payment, 4_001, "2026-01-21")
        .await;
    let (_, early) = api
        .refund(api.grain, PAYER, &payment, 1, "2026-01-19")
        .await;
    let tomorrow = (today() + Duration::days(1)).to_string();
    let (_, late) = api.refund(api.grain, PAYER, &payment, 1, &tomorrow).await;
    assert_eq!(code(&over), "card_refund_over_purchase");
    assert_eq!(early["error"]["field"], "refunded_on", "{early}");
    assert_eq!(late["error"]["message"], AFTER_TODAY, "{late}");
    for (company_id, who) in [(api.grain, REVERSER), (api.farm, Who::Owner)] {
        let (_, body) = api.reverse(company_id, who, &payment["id"]).await;
        assert_eq!(code(&body), "card_purchase_has_refund");
    }

    for company_id in [api.grain, api.farm] {
        let reduction: Uuid = sqlx::query_scalar(
            "SELECT id FROM finance.settlements WHERE company_id = $1 AND offset_id IS NOT NULL",
        )
        .bind(company_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let uri = format!("/settlements/{reduction}");
        let (_, body) = api
            .finance(company_id, Method::DELETE, &uri, reversal())
            .await;
        assert_eq!(code(&body), "settlement_of_intercompany_refund");
    }
    let credit: Uuid =
        sqlx::query_scalar("SELECT id FROM finance.card_entries WHERE kind = 'credit'")
            .fetch_one(&pool)
            .await
            .unwrap();
    let uri = format!("/card-entries/{credit}");
    let (_, body) = api.finance(api.farm, Method::DELETE, &uri, None).await;
    assert_eq!(code(&body), "transaction_from_intercompany_payment");
    assert_eq!(api.rows().await, before);

    let title = api.payable(500).await;
    let mut on_an_account = purchase(title, &card, 500, "2026-01-20", 1);
    on_an_account["account_id"] = json!(api.card);
    on_an_account["installments"] = Value::Null;
    let (_, paid) = api.pay_as(PAYER, on_an_account).await;
    assert_eq!(paid["data"]["credit_card"], false);
    let (_, body) = api
        .refund(api.grain, PAYER, &paid["data"], 100, "2026-01-21")
        .await;
    assert_eq!(code(&body), "intercompany_refund_card_only");
}

#[sqlx::test(migrations = false)]
async fn who_refunds_changes_when_the_offer_ends(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let forbidden = StatusCode::FORBIDDEN;
    let on = "2026-01-21";

    for (company_id, who) in [
        (api.grain, Who::Member(&["settlement:create"])),
        (api.grain, Who::Key),
        (api.farm, PAYER),
    ] {
        let (status, body) = api.refund(company_id, who, &payment, 100, on).await;
        assert_eq!(status, forbidden, "{body}");
    }
    let (status, _) = api.refund(api.third, Who::Owner, &payment, 100, on).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, refund) = api.refund(api.grain, PAYER, &payment, 100, on).await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");

    let uri = format!("/sharing-links/{}/offers/{}", api.link, card.account_id);
    let (status, body) = api
        .call(api.farm, Who::Owner, Method::DELETE, &uri, None)
        .await;
    assert!(status.is_success(), "{body}");
    assert_eq!(api.seen_by_b(&payment).await["data"]["credit_card"], true);

    let (status, _) = api.refund(api.grain, PAYER, &payment, 100, on).await;
    assert_eq!(status, forbidden);
    let (status, _) = api.undo_refund(api.grain, REVERSER, &refund).await;
    assert_eq!(status, forbidden);
    for company_id in [api.grain, api.farm] {
        let (status, body) = api.refund(company_id, Who::Owner, &payment, 100, on).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_refund_reads_b_s_month_first_and_hides_why_a_s_card_refuses(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let on = "2026-02-10";
    let (_, refund) = api.refund(api.grain, PAYER, &payment, 100, on).await;
    api.close_card(&card, "2026-02-01", "counted").await;
    let before = api.rows().await;

    assert_unavailable(
        &api.refund(api.grain, PAYER, &payment, 100, on).await,
        NOT_REFUNDED_NOW,
    );
    assert_unavailable(
        &api.undo_refund(api.grain, REVERSER, &refund).await,
        REFUND_NOT_UNDONE_NOW,
    );
    let (_, to_a) = api.refund(api.farm, Who::Owner, &payment, 100, on).await;
    assert_eq!(code(&to_a), "period_closed", "{to_a}");

    api.close_b("2026-02-01").await;
    for (_, body) in [
        api.refund(api.grain, PAYER, &payment, 100, on).await,
        api.undo_refund(api.grain, REVERSER, &refund).await,
        api.refund(api.farm, Who::Owner, &payment, 100, on).await,
    ] {
        assert_eq!(code(&body), "period_closed");
        let message = body["error"]["message"].as_str().unwrap();
        assert!(message.starts_with("O mês 02/2026 está fechado na empresa Cerealista Pioneiro."));
    }
    assert_eq!(api.rows().await, before);
}

impl Api {
    /// Closes the month of these companies while the request waits, after its own checks.
    async fn closed_meanwhile(
        &self,
        companies: &[Uuid],
        month: &str,
        request: impl Future<Output = (StatusCode, Value)>,
    ) -> (StatusCode, Value) {
        let month = date(month);
        let mut closer = self.pool.begin().await.unwrap();
        for company_id in companies {
            shared_kernel::period_lock::hold_periods(&mut closer, &[(*company_id, month)])
                .await
                .unwrap();
            sqlx::query(
                "INSERT INTO finance.month_closes
                   (id, company_id, month, closed_by, closed_at, close_cause)
                 VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), now(), 'manual')",
            )
            .bind(company_id)
            .bind(month)
            .execute(&mut *closer)
            .await
            .unwrap();
        }
        let close = async {
            let waiting = "SELECT count(*) FROM pg_stat_activity
                 WHERE datname = current_database() AND wait_event_type = 'Lock'";
            for _ in 0..400 {
                if self.scalar(waiting).await > 0 {
                    closer.commit().await.unwrap();
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            panic!("nothing waited for the closing");
        };
        let (answer, ()) = tokio::join!(request, close);
        sqlx::query(
            "UPDATE finance.month_closes
             SET reopened_by = gen_random_uuid(), reopened_at = now(),
                 reopen_reason = 'Fechado para o teste', reopen_cause = 'month_reopen'
             WHERE reopened_at IS NULL",
        )
        .execute(&self.pool)
        .await
        .unwrap();
        answer
    }
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_meanwhile_is_named_only_when_it_is_b_s(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let refunded = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let on = "2026-01-21";
    let (status, refund) = api.refund(api.grain, PAYER, &refunded, 100, on).await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let title = api.payable(9_000).await;
    sqlx::query("UPDATE finance.accounts SET restored_at = now() WHERE id = $1")
        .bind(card.account_id)
        .execute(&pool)
        .await
        .unwrap();
    let before = api.rows().await;
    let paid = || purchase(title, &card, 9_000, "2026-01-20", 1);
    let named = |answer: &(StatusCode, Value), company: &str| {
        let (status, body) = answer;
        assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(code(body), "period_closed");
        let message = body["error"]["message"].as_str().unwrap();
        let expected = format!("O mês 01/2026 está fechado na empresa {company}.");
        assert!(message.starts_with(&expected), "{message}");
    };
    let month = "2026-01-01";

    let of_a = [api.farm];
    let answer = api.closed_meanwhile(&of_a, month, api.pay_as(PAYER, paid()));
    assert_unavailable(&answer.await, NOT_NOW);
    let answer = api.closed_meanwhile(
        &of_a,
        month,
        api.reverse(api.grain, REVERSER, &payment["id"]),
    );
    assert_unavailable(&answer.await, NOT_REVERSED_NOW);
    let answer = api.closed_meanwhile(
        &of_a,
        month,
        api.reverse(api.farm, Who::Owner, &payment["id"]),
    );
    named(&answer.await, "Fazenda São Carlos");
    let again = api.refund(api.grain, PAYER, &refunded, 100, on);
    let answer = api.closed_meanwhile(&of_a, month, again);
    assert_unavailable(&answer.await, NOT_REFUNDED_NOW);
    let undone = api.undo_refund(api.grain, REVERSER, &refund);
    let answer = api.closed_meanwhile(&of_a, month, undone);
    assert_unavailable(&answer.await, REFUND_NOT_UNDONE_NOW);

    let mut both = [api.farm, api.grain];
    both.sort();
    for companies in [&[api.grain][..], &both[..]] {
        let answer = api.closed_meanwhile(companies, month, api.pay_as(PAYER, paid()));
        named(&answer.await, "Cerealista Pioneiro");
        let again = api.refund(api.grain, PAYER, &refunded, 100, on);
        let answer = api.closed_meanwhile(companies, month, again);
        named(&answer.await, "Cerealista Pioneiro");
        let undone = api.undo_refund(api.grain, REVERSER, &refund);
        let answer = api.closed_meanwhile(companies, month, undone);
        named(&answer.await, "Cerealista Pioneiro");
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_meanwhile_in_either_company_refuses_an_ordinary_account(pool: PgPool) {
    let api = Api::new(&pool).await;
    let (_, payment) = api.pay(9_000).await;
    let title = api.payable(9_000).await;
    let before = api.rows().await;
    let month = "2026-11-01";

    for (company, name) in [
        (api.grain, "Cerealista Pioneiro"),
        (api.farm, "Fazenda São Carlos"),
    ] {
        let closed = [company];
        let paid = api.pay_as(PAYER, Api::body(title, api.card, 9_000));
        let paid = api.closed_meanwhile(&closed, month, paid).await;
        let by_b = api.reverse(api.grain, REVERSER, &payment["id"]);
        let by_b = api.closed_meanwhile(&closed, month, by_b).await;
        let by_a = api.reverse(api.farm, Who::Owner, &payment["id"]);
        let by_a = api.closed_meanwhile(&closed, month, by_a).await;

        for (status, body) in [paid, by_b, by_a] {
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
            assert_eq!(code(&body), "period_closed");
            assert_eq!(
                body["error"]["message"],
                format!(
                    "O mês 11/2026 está fechado na empresa {name}. Lançamentos entre empresas precisam do mês aberto nas duas."
                )
            );
        }
    }
    assert_eq!(api.rows().await, before);
}

#[sqlx::test(migrations = false)]
async fn a_refund_sent_twice_is_one_and_needs_its_key(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let key = Some(Uuid::now_v7());
    let send = |body: Value, key| api.refund_with(api.grain, Who::Owner, &payment, body, key);
    let body = json!({ "amount": 100, "refunded_on": "2026-01-21" });

    let (created, first) = send(body.clone(), key).await;
    let (again, second) = send(body.clone(), key).await;
    let (_, other) = send(json!({ "amount": 101, "refunded_on": "2026-01-21" }), key).await;
    let (without, _) = send(body, None).await;

    assert_eq!((created, again), (StatusCode::CREATED, StatusCode::OK));
    assert_eq!(first["data"]["id"], second["data"]["id"]);
    assert_eq!(code(&other), "idempotency_key_reused");
    assert_eq!(without, StatusCode::BAD_REQUEST);
    assert_eq!(api.refunded_expense().await, 100);
}

#[sqlx::test(migrations = false)]
async fn two_refunds_at_once_never_pass_the_purchase(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let on = "2026-01-21";

    let (one, two) = tokio::join!(
        api.refund(api.grain, PAYER, &payment, 5_000, on),
        api.refund(api.farm, Who::Owner, &payment, 5_000, on)
    );

    let created = [&one, &two]
        .iter()
        .filter(|(status, _)| *status == StatusCode::CREATED)
        .count();
    assert_eq!(created, 1, "{one:?} {two:?}");
    assert_eq!(api.refunded_expense().await, 5_000);
    api.owes(&card, 4_000).await;
}

/// The commits the use cases decided on before the other one was there: only the payment's lock
/// and what is read after it can refuse them.
#[sqlx::test(migrations = false)]
async fn a_refund_and_a_reversal_at_once_leave_only_one(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;

    for _ in 0..5 {
        let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
        let (refund, reversal) = tokio::join!(
            api.refund(api.grain, PAYER, &payment, 5_000, "2026-01-21"),
            api.reverse(api.farm, Who::Owner, &payment["id"])
        );
        let done = (
            refund.0 == StatusCode::CREATED,
            reversal.0 == StatusCode::NO_CONTENT,
        );
        assert!(done.0 != done.1, "{refund:?} {reversal:?}");
        let both = api
            .scalar(
                "SELECT count(*) FROM finance.intercompany_refunds r
                 JOIN finance.intercompany_payments p ON p.id = r.payment_id
                 WHERE r.reversed_at IS NULL AND p.deleted_at IS NOT NULL",
            )
            .await;
        assert_eq!(both, 0);
    }
}

#[sqlx::test(migrations = false)]
async fn the_payment_s_lock_refuses_what_was_decided_before_another_refund(pool: PgPool) {
    use crate::application::repositories::traits::unit_of_work::{
        INTERCOMPANY_REFUND_GONE, PAYMENT_REFUNDED,
    };
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let (_, body) = api
        .refund(api.grain, PAYER, &payment, 5_000, "2026-01-21")
        .await;
    let sharing = repositories(&pool).sharing;
    let stored = sharing
        .intercompany_refund(api.grain, id(&body["data"]["id"]))
        .await
        .unwrap()
        .unwrap();
    let mut paid = sharing
        .intercompany_payment(api.grain, id(&payment["id"]))
        .await
        .unwrap()
        .unwrap();
    paid.reverse(Uuid::now_v7(), chrono::Utc::now());
    let conflict = |refund: Option<Stored<_>>, reversal: Option<Stored<_>>| {
        let mut changes = Api::audited();
        changes.intercompany_refunds.extend(refund);
        changes.intercompany_payments.extend(reversal);
        let pool = pool.clone();
        async move {
            match PgUnitOfWork::new(pool).commit(changes).await {
                Err(shared_kernel::RepositoryError::Conflict(name)) => name,
                other => panic!("{other:?}"),
            }
        }
    };

    let mut over = stored.clone();
    over.id = Uuid::now_v7();
    assert_eq!(
        conflict(Some(Stored::New(over)), None).await,
        "card_refund_over_purchase"
    );
    assert_eq!(
        conflict(None, Some(Stored::Changed(paid))).await,
        PAYMENT_REFUNDED
    );
    let mut gone = stored;
    gone.id = Uuid::now_v7();
    gone.reverse(Uuid::now_v7());
    assert_eq!(
        conflict(Some(Stored::Changed(gone)), None).await,
        INTERCOMPANY_REFUND_GONE
    );
}

#[sqlx::test(migrations = false)]
async fn each_side_reads_the_ids_that_open_a_refund_and_its_payment(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    api.settle_the_debt(9_000).await;
    let mut refunds = Vec::new();
    for _ in 0..2 {
        let (status, refund) = api
            .refund(api.grain, PAYER, &payment, 1_000, "2026-01-21")
            .await;
        assert_eq!(status, StatusCode::CREATED, "{refund}");
        refunds.push(refund);
    }
    let bill: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE card_id = $1")
        .bind(card.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let of_a = async |refunded: Vec<Uuid>| {
        let statement = api
            .read(
                api.farm,
                &format!("/transactions?account_id={}", card.account_id),
            )
            .await;
        let bill = api.read(api.farm, &format!("/card-bills/{bill}")).await;
        for rows in [&statement["data"], &bill["data"]["lines"]] {
            let rows = rows.as_array().unwrap();
            let mut found: Vec<Uuid> = rows
                .iter()
                .filter(|row| !row["intercompany"]["refund_id"].is_null())
                .map(|row| id(&row["intercompany"]["refund_id"]))
                .collect();
            found.sort();
            assert_eq!(found, refunded, "{rows:?}");
            assert!(
                rows.iter()
                    .all(|row| row["intercompany"]["payment_id"] == payment["id"])
            );
        }
    };
    let ids: Vec<Uuid> = refunds
        .iter()
        .map(|refund| id(&refund["data"]["id"]))
        .collect();
    of_a(ids.clone()).await;

    for (company_id, origin) in [
        (api.grain, "intercompany_refund_receivable"),
        (api.farm, "intercompany_refund_payable"),
        (api.grain, "intercompany_payable"),
        (api.farm, "intercompany_receivable"),
    ] {
        let titles = api
            .read(company_id, &format!("/titles?origin={origin}"))
            .await;
        let titles = titles["data"].as_array().unwrap();
        assert!(!titles.is_empty());
        for title in titles {
            assert_eq!(title["intercompany_payment_id"], payment["id"], "{origin}");
        }
    }

    let (status, body) = api.undo_refund(api.farm, Who::Owner, &refunds[0]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    of_a(vec![ids[1]]).await;
}

#[sqlx::test(migrations = false)]
async fn a_moves_b_s_purchase_between_its_bills_and_b_sees_the_same(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let entry: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    let moved = async |shift: i16| {
        let uri = format!("/card-entries/{entry}/move");
        api.finance(
            api.farm,
            Method::POST,
            &uri,
            Some(json!({ "shift": shift })),
        )
        .await
    };
    let owing = async || {
        let bills = api.bills(&card).await.into_iter();
        bills.filter(|(_, open)| *open > 0).collect::<Vec<_>>()
    };
    let seen = api.seen_by_b(&payment).await;
    let debts = api.debts().await;
    api.close_b("2026-01-01").await;

    let (status, body) = moved(1).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(owing().await, [("2026-03-05".to_string(), 9_000)]);
    api.owes(&card, 9_000).await;
    assert_eq!(api.seen_by_b(&payment).await, seen);
    assert_eq!(api.debts().await, debts);

    api.close_card(&card, "2026-01-01", "bill").await;
    let (_, body) = moved(0).await;
    assert_eq!(code(&body), "period_closed", "{body}");
    assert_eq!(owing().await, [("2026-03-05".to_string(), 9_000)]);
}

#[sqlx::test(migrations = false)]
async fn a_credit_card_not_offered_yet_only_lets_the_undoing_through(pool: PgPool) {
    let mut api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &payment, 3_000, "2026-02-10")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let title = api.payable(9_000).await;
    let before = api.rows().await;
    api.sharing = sharing_router(pool.clone(), api.owners.clone());

    let (status, body) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(code(&body), "credit_cards_not_offered");
    for (company_id, who) in [(api.grain, PAYER), (api.farm, Who::Owner)] {
        let (status, body) = api
            .refund(company_id, who, &payment, 1_000, "2026-02-10")
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(code(&body), "credit_cards_not_offered");
    }
    assert_eq!(api.rows().await, before);
    api.pay(1_000).await;

    let (status, body) = api.undo_refund(api.farm, Who::Owner, &refund).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (status, body) = api.reverse(api.farm, Who::Owner, &payment["id"]).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    api.owes(&card, 0).await;
}

#[sqlx::test(migrations = false)]
async fn a_refund_is_a_line_of_the_planting_s_expenses(pool: PgPool) {
    use crate::infra::database::queries::find_planting_expenses;
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let planting = Uuid::now_v7();
    sqlx::query("UPDATE finance.titles SET planting_id = $2 WHERE id = $1")
        .bind(title)
        .bind(planting)
        .execute(&pool)
        .await
        .unwrap();
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &paid["data"], 3_000, "2026-02-10")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");

    let lines = find_planting_expenses(&pool, api.grain, &[planting])
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let totals = crate::find_totals_of_plantings(&mut conn, api.grain, &[planting], true)
        .await
        .unwrap();

    let refunded = lines.iter().find(|line| line.amount == -3_000).unwrap();
    assert_eq!(refunded.description, "Reembolso no cartão");
    assert_eq!(lines.len(), 2);
    assert_eq!(
        totals,
        [(planting, lines.iter().map(|line| line.amount).sum())]
    );
}

#[sqlx::test(migrations = false)]
async fn a_refund_or_its_undo_that_waited_for_a_purge_finds_no_payment(pool: PgPool) {
    use crate::application::repositories::traits::unit_of_work::PAYMENT_GONE;
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    for side in [
        "expense_company_id = NULL, settlement_id = NULL, payable_title_id = NULL",
        "account_company_id = NULL, account_id = NULL, transaction_id = NULL,
         receivable_title_id = NULL",
    ] {
        for undo in [false, true] {
            let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
            let (_, body) = api
                .refund(api.grain, PAYER, &payment, 100, "2026-01-21")
                .await;
            let mut refund = repositories(&pool)
                .sharing
                .intercompany_refund(api.grain, id(&body["data"]["id"]))
                .await
                .unwrap()
                .unwrap();
            let mut changes = Api::audited();
            changes.intercompany_refunds.push(if undo {
                refund.reverse(Uuid::now_v7());
                Stored::Changed(refund)
            } else {
                refund.id = Uuid::now_v7();
                Stored::New(refund)
            });
            let mut purge = pool.begin().await.unwrap();
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "UPDATE finance.intercompany_payments SET {side}, link_id = NULL WHERE id = $1"
            )))
            .bind(id(&payment["id"]))
            .execute(&mut *purge)
            .await
            .unwrap();
            let unit = PgUnitOfWork::new(pool.clone());
            let waiting = tokio::spawn(async move { unit.commit(changes).await });
            let waits = async {
                while api
                    .scalar(
                        "SELECT count(*) FROM pg_stat_activity
                         WHERE datname = current_database() AND wait_event_type = 'Lock'",
                    )
                    .await
                    == 0
                {
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(std::time::Duration::from_secs(10), waits)
                .await
                .unwrap();
            purge.commit().await.unwrap();

            match waiting.await.unwrap() {
                Err(shared_kernel::RepositoryError::Conflict(name)) => {
                    assert_eq!(name, PAYMENT_GONE, "{side} {undo}")
                }
                other => panic!("{side} {undo}: {other:?}"),
            }
        }
    }
}

#[sqlx::test(migrations = false)]
async fn each_company_s_purge_leaves_the_refund_to_the_other_until_the_last(pool: PgPool) {
    for grain_first in [true, false] {
        let api = Api::new(&pool).await;
        let card = api.offered_card().await;
        let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
        api.settle_the_debt(8_000).await;
        let (status, refund) = api
            .refund(api.grain, PAYER, &payment, 5_000, "2026-02-10")
            .await;
        assert_eq!(status, StatusCode::CREATED, "{refund}");
        let data = PgCompanyDataRepository::new(pool.clone());
        let (first, last, who) = if grain_first {
            (api.grain, api.farm, Who::Owner)
        } else {
            (api.farm, api.grain, REVERSER)
        };

        assert_eq!(data.count(first).await.unwrap().intercompany_refunds, 1);
        api.purge(first).await;
        assert!(data.count(first).await.unwrap().is_empty());
        assert_eq!(data.count(last).await.unwrap().intercompany_refunds, 1);
        let (_, body) = api.undo_refund(last, who, &refund).await;
        assert_eq!(code(&body), "intercompany_payment_side_purged", "{body}");

        api.purge(last).await;
        assert!(data.count(last).await.unwrap().is_empty());
        let left = "SELECT count(*) FROM finance.intercompany_refunds";
        assert_eq!(api.scalar(left).await, 0);
    }
}

#[sqlx::test(migrations = false)]
async fn a_payroll_refund_names_nothing_and_keeps_its_mark(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1)",
    )
    .bind(title)
    .execute(&pool)
    .await
    .unwrap();
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;

    let (status, body) = api
        .refund(api.grain, PAYER, &paid["data"], 100, "2026-01-21")
        .await;

    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        api.refund_description().await,
        "Reembolso da Cerealista Pioneiro"
    );
    let marked = "SELECT count(*) FROM finance.intercompany_refunds WHERE payroll";
    assert_eq!(api.scalar(marked).await, 1);
}

#[sqlx::test(migrations = false)]
async fn b_s_payroll_purchase_and_its_refund_are_payroll_entries_of_a(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let payment = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &payment, 100, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let entries: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM finance.card_entries")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(entries.len(), 2);
    let answers = async |granted: &'static [&'static str], entry: Uuid| {
        let send = async |method: Method, uri: String, body: Option<Value>| {
            let who = Who::Member(granted);
            api.send(&api.finance, api.farm, who, method, &uri, body)
                .await
        };
        let shift = Some(json!({ "shift": 0 }));
        let (moved, _) = send(Method::POST, format!("/card-entries/{entry}/move"), shift).await;
        let (removed, _) = send(Method::DELETE, format!("/card-entries/{entry}"), None).await;
        (moved, removed)
    };
    const CLERK: &[&str] = &["settlement:update", "transaction:delete"];
    const PAYROLL: &[&str] = &["settlement:update", "transaction:delete", "payroll:read"];
    let seen = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    let unseen = (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND);

    for entry in &entries {
        assert_eq!(answers(CLERK, *entry).await, seen);
    }
    for mark in ["true", "NULL"] {
        let change = format!("UPDATE finance.intercompany_payments SET payroll = {mark}");
        sqlx::raw_sql(sqlx::AssertSqlSafe(change))
            .execute(&pool)
            .await
            .unwrap();
        for entry in &entries {
            assert_eq!(answers(CLERK, *entry).await, unseen);
            assert_eq!(answers(PAYROLL, *entry).await, seen);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn both_sides_of_a_payroll_payment_and_refund_follow_the_payroll_rule(pool: PgPool) {
    use crate::infra::database::export::export_company;
    use crate::infra::database::queries::find_payroll_record_ids;
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    api.settle_the_debt(8_000).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &paid["data"], 3_000, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let ids = async |company_id: Uuid| {
        let mut ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM finance.titles WHERE company_id = $1
             UNION ALL SELECT id FROM finance.settlements WHERE company_id = $1
             UNION ALL SELECT id FROM finance.transactions
               WHERE company_id = $1 AND origin = 'intercompany'
             UNION ALL SELECT id FROM finance.card_entries WHERE company_id = $1
             UNION ALL SELECT id FROM finance.expense_refunds WHERE company_id = $1
             UNION ALL SELECT id FROM finance.intercompany_payments
             UNION ALL SELECT id FROM finance.intercompany_refunds",
        )
        .bind(company_id)
        .fetch_all(&pool)
        .await
        .unwrap();
        ids.sort();
        ids
    };
    let hidden = async |company_id: Uuid| {
        let mut found = find_payroll_record_ids(&pool, company_id).await.unwrap();
        found.sort();
        found.dedup();
        found
    };
    let bill: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE card_id = $1")
        .bind(card.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let lines = async |who: Who<'_>| {
        let uri = format!("/card-bills/{bill}");
        let (status, body) = api
            .send(&api.finance, api.farm, who, Method::GET, &uri, None)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| (line["payroll"] == true, line["description"].to_string()))
            .collect::<Vec<_>>()
    };
    let reader = Who::Member(&["title:read", "settlement:read"]);
    for company_id in [api.grain, api.farm] {
        assert!(hidden(company_id).await.is_empty());
    }
    assert!(lines(reader).await.iter().all(|(payroll, _)| !payroll));

    let marked = "UPDATE finance.intercompany_payments SET payroll = ";
    for change in [
        format!("{marked} true"),
        format!("{marked} NULL"),
        format!(
            "{marked} false; UPDATE finance.categories SET is_payroll = true
             WHERE id = (SELECT category_id FROM finance.titles WHERE id = '{title}')"
        ),
    ] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(change))
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(hidden(api.farm).await, ids(api.farm).await);
        let mut of_b = hidden(api.grain).await;
        of_b.extend([title, id(&paid["data"]["expense"]["settlement_id"])]);
        of_b.sort();
        of_b.dedup();
        assert_eq!(of_b, ids(api.grain).await);
        for (payroll, description) in lines(reader).await {
            assert!(
                payroll && description == "\"Pagamento de pessoal\"",
                "{description}"
            );
        }
    }
    assert_eq!(hidden(api.grain).await, ids(api.grain).await);
    assert!(hidden(api.third).await.is_empty());

    for (company_id, side) in [(api.grain, "Despesa"), (api.farm, "Cartão")] {
        let file = export_company(&pool, company_id)
            .await
            .unwrap()
            .into_iter()
            .find(|entry| entry.path() == "financeiro/reembolsos_entre_companhias.csv")
            .unwrap();
        let text = String::from_utf8(file.bytes().to_vec()).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.contains(&format!(";{side};")), "{text}");
        assert!(text.contains("30,00") && text.contains("10,00"), "{text}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_receipt_of_a_bill_with_b_s_payroll_is_restricted_in_a(pool: PgPool) {
    use crate::application::usecases::document::read::GetDocumentUseCase;
    use crate::enterprise::entities::document::LinkTarget;
    use crate::enterprise::value_objects::doc_type::DocType;
    use crate::infra::database::document_tests::{Docs, form, pdf};
    let api = Api::new(&pool).await;
    let mut docs = Docs::new(&pool).await;
    docs.kit.company_id = api.farm;
    let card = api.offered_card().await;
    api.buy(&card, 9_000, "2026-01-20", 1).await;
    let bill: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE card_id = $1")
        .bind(card.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, paid) = api
        .finance(
            api.farm,
            Method::POST,
            &format!("/card-bills/{bill}/payments"),
            Some(json!({
                "account_id": card.bank["id"], "amount": 9_000, "expected_open_amount": 9_000,
                "paid_on": "2026-02-05"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");
    let target = LinkTarget::CardBillPayment(id(&paid["data"]["id"]));
    let receipt = docs
        .attach(form(DocType::Comprovante, &[target]), pdf("fatura"))
        .await;
    let seen = async |actor: Actor| {
        GetDocumentUseCase::new(docs.documents())
            .handle(&actor, receipt.view.document.id())
            .await
            .is_ok()
    };
    assert!(seen(docs.clerk()).await);

    for mark in ["true", "NULL"] {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "UPDATE finance.intercompany_payments SET payroll = {mark}"
        )))
        .execute(&pool)
        .await
        .unwrap();
        assert!(!seen(docs.clerk()).await, "{mark}");
        assert!(seen(docs.owner()).await, "{mark}");
    }

    sqlx::raw_sql(
        "UPDATE finance.intercompany_payments SET payroll = false;
         UPDATE finance.categories SET is_payroll = true
         WHERE id IN (SELECT t.category_id FROM finance.titles t
                      JOIN finance.settlements s ON s.title_id = t.id
                      JOIN finance.intercompany_payments p ON p.settlement_id = s.id)",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(!seen(docs.clerk()).await);
    api.purge(api.grain).await;
    assert!(!seen(docs.clerk()).await);
    assert!(seen(docs.owner()).await);
}

#[sqlx::test(migrations = false)]
async fn the_amounts_of_a_refund_are_read_in_the_audit_by_who_reads_the_payment(pool: PgPool) {
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let ordinary = api.buy(&card, 9_000, "2026-01-20", 1).await;
    let title = api.payable(9_000).await;
    sqlx::query(
        "UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = $1)",
    )
    .bind(title)
    .execute(&pool)
    .await
    .unwrap();
    let (status, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{paid}");

    for payment in [&ordinary, &paid["data"]] {
        let (status, refund) = api
            .refund(api.grain, Who::Owner, payment, 1_000, "2026-01-21")
            .await;
        assert_eq!(status, StatusCode::CREATED, "{refund}");
        let (status, body) = api.undo_refund(api.grain, Who::Owner, &refund).await;
        assert!(status.is_success(), "{body}");
    }

    for (action, personal) in [
        (
            "finance.intercompany_refund.create",
            json!(["/amount", "/reduced_amount"]),
        ),
        ("finance.intercompany_refund.remove", json!(["/amount"])),
    ] {
        let copies = api.audits(action).await;
        let readers: Vec<&Value> = copies.iter().map(|copy| &copy["read_permission"]).collect();
        assert_eq!(
            readers,
            ["title:read", "title:read", "payroll:read", "payroll:read"],
            "{action}"
        );
        for copy in &copies {
            assert_eq!(copy["personal_fields"], personal, "{action}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn a_payment_is_payroll_by_its_mark_its_title_or_a_purge(pool: PgPool) {
    use crate::infra::database::queries::find_payroll_record_ids;
    let api = Api::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    let payment = id(&paid["data"]["id"]);
    let category: Uuid = sqlx::query_scalar("SELECT category_id FROM finance.titles WHERE id = $1")
        .bind(title)
        .fetch_one(&pool)
        .await
        .unwrap();
    let bill: Uuid = sqlx::query_scalar("SELECT id FROM finance.card_bills WHERE card_id = $1")
        .bind(card.id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let uri = format!("/card-bills/{bill}");

    for state in ["payroll", "left", "purged"] {
        if state == "purged" {
            api.purge(api.grain).await;
        } else {
            sqlx::query("UPDATE finance.categories SET is_payroll = $2 WHERE id = $1")
                .bind(category)
                .bind(state == "payroll")
                .execute(&pool)
                .await
                .unwrap();
        }
        for mark in [Some(true), Some(false), None] {
            sqlx::query("UPDATE finance.intercompany_payments SET payroll = $1")
                .bind(mark)
                .execute(&pool)
                .await
                .unwrap();
            let expected = mark != Some(false) || state != "left";
            let hidden = find_payroll_record_ids(&pool, api.farm).await.unwrap();
            assert_eq!(hidden.contains(&payment), expected, "{state} {mark:?}");
            let who = Who::Member(&["title:read", "settlement:read"]);
            let (status, body) = api
                .send(&api.finance, api.farm, who, Method::GET, &uri, None)
                .await;
            assert_eq!(status, StatusCode::OK, "{body}");
            let line = &body["data"]["lines"][0];
            assert_eq!(line["payroll"] == true, expected, "{state} {mark:?}");
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_documents_of_a_payroll_refund_are_restricted_on_both_sides(pool: PgPool) {
    use crate::application::usecases::document::read::GetDocumentUseCase;
    use crate::enterprise::entities::document::LinkTarget;
    use crate::enterprise::value_objects::doc_type::DocType;
    use crate::infra::database::document_tests::{Docs, form, pdf};
    let api = Api::new(&pool).await;
    let mut docs = Docs::new(&pool).await;
    let card = api.offered_card().await;
    let title = api.payable(9_000).await;
    let (_, paid) = api
        .pay_as(PAYER, purchase(title, &card, 9_000, "2026-01-20", 1))
        .await;
    api.settle_the_debt(8_000).await;
    let (status, refund) = api
        .refund(api.grain, PAYER, &paid["data"], 3_000, "2026-01-21")
        .await;
    assert_eq!(status, StatusCode::CREATED, "{refund}");
    let (receivable, payable): (Uuid, Uuid) = sqlx::query_as(
        "SELECT expense_receivable_id, account_payable_id FROM finance.intercompany_refunds",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (bill, open): (Uuid, i64) =
        sqlx::query_as("SELECT id, open_amount FROM finance.card_bill_figures($1)")
            .bind(card.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let (status, settled) = api
        .finance(
            api.farm,
            Method::POST,
            &format!("/card-bills/{bill}/payments"),
            Some(json!({
                "account_id": card.bank["id"], "amount": open, "expected_open_amount": open,
                "paid_on": "2026-02-05"
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{settled}");
    let mut attached = Vec::new();
    for (company_id, doc_type, target, marker) in [
        (
            api.grain,
            DocType::Outro,
            LinkTarget::Title(receivable),
            "b",
        ),
        (api.farm, DocType::Outro, LinkTarget::Title(payable), "a"),
        (
            api.farm,
            DocType::Comprovante,
            LinkTarget::CardBillPayment(id(&settled["data"]["id"])),
            "fatura",
        ),
    ] {
        docs.kit.company_id = company_id;
        let answer = docs.attach(form(doc_type, &[target]), pdf(marker)).await;
        attached.push((docs.clerk(), docs.owner(), answer.view.document.id()));
    }
    let seen = async || {
        let mut seen = Vec::new();
        for (clerk, owner, document) in &attached {
            let get = GetDocumentUseCase::new(docs.documents());
            assert!(get.handle(owner, *document).await.is_ok());
            let get = GetDocumentUseCase::new(docs.documents());
            seen.push(get.handle(clerk, *document).await.is_ok());
        }
        seen
    };
    let run = async |sql: String| {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap();
    };
    assert_eq!(seen().await, [true; 3]);

    for mark in ["true", "NULL"] {
        run(format!(
            "UPDATE finance.intercompany_payments SET payroll = {mark}"
        ))
        .await;
        assert_eq!(seen().await, [false; 3], "{mark}");
    }
    run(format!(
        "UPDATE finance.intercompany_payments SET payroll = false;
         UPDATE finance.categories SET is_payroll = true
         WHERE id = (SELECT category_id FROM finance.titles WHERE id = '{title}')"
    ))
    .await;
    assert_eq!(seen().await, [false; 3]);

    let other = api.payable(1).await;
    let category: Uuid = sqlx::query_scalar("SELECT category_id FROM finance.titles WHERE id = $1")
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
    let (status, body) = api
        .finance(
            api.grain,
            Method::PATCH,
            &format!("/titles/{title}"),
            Some(json!({ "category_id": category })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(seen().await, [false; 3]);
}
