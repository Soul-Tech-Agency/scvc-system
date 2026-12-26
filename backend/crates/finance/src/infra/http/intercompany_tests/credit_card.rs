//! ADR 0053 D10: the payment with a credit card another company offered, and its reversal.
use super::*;
use crate::application::usecases::card::register::{
    OpeningDebt, RegisterCardRequest, RegisterCardUseCase, RegisterCredit,
};

const NOT_NOW: &str =
    "Este cartão não pode ser usado agora. Fale com um dono da Fazenda São Carlos.";
const NOT_REVERSED_NOW: &str =
    "Este pagamento não pode ser estornado agora. Fale com um dono da Fazenda São Carlos.";

struct Card {
    id: Uuid,
    account_id: Uuid,
    bank: Value,
}

impl Api {
    /// A credit card of A that closes on the 25th, due on the 5th, offered to B.
    async fn offered_card(&self) -> Card {
        let (status, bank) = self
            .finance(
                self.farm,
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
                &self.actor(self.farm, Who::Owner),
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
        let account_id = card.credit.unwrap().card.account_id();
        self.offer(account_id).await;
        Card {
            id: card.card.id(),
            account_id,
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
    assert_eq!(status, StatusCode::CREATED, "{body}");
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
