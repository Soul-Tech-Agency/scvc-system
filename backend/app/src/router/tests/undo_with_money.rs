//! User, 2026-12-29: a ticket whose sale has money is reversed only after the receipt is reversed.
//! Black box through the router and the dispatcher, with the real `finance` behind the stock.
use super::*;

const LOAD: i64 = 10_000_000;

fn day(offset: i64) -> String {
    (chrono::Utc::now()
        .with_timezone(&chrono_tz::America::Sao_Paulo)
        .date_naive()
        + chrono::TimeDelta::days(offset))
    .to_string()
}

struct Sold {
    ticket: String,
    sale: String,
    buyer: String,
    account: String,
}

impl NegativeStockWorld<'_> {
    async fn ok(&self, method: &str, path: &str, body: Option<Value>) -> Value {
        let (status, answer) = self.call(method, path, body).await;
        assert!(status.is_success(), "{method} {path} {status} {answer}");
        answer
    }

    /// A load of the company's own grain that left for a buyer: a sale waiting for its price.
    async fn sold(&self) -> Sold {
        let producer = self
            .producer("Produtor", "(14) 98888-7777", "529.982.247-25")
            .await;
        let buyer = self
            .created(
                "/partners",
                json!({ "name": "Compradora", "phone": "(14) 98888-7778",
                    "document": "111.444.777-35", "types": ["customer"] }),
            )
            .await;
        let account = self
            .created(
                "/accounts",
                json!({ "name": "Caixa", "kind": "cash", "opening_balance": 0,
                    "opening_on": "2026-01-01" }),
            )
            .await;
        self.ticket("9701", "inbound", 55_000, ("15", "Produtor", &producer))
            .await;
        self.to_stock().await;
        self.created(
            "/purchases",
            json!({ "producer_id": producer, "product_id": self.soy, "quantity": 2 * LOAD,
                "purchased_on": day(0), "harvest_id": self.harvest }),
        )
        .await;
        self.api.dispatcher.deliver_pending().await;

        let (status, _, outbound) = self
            .api
            .call(
                "POST",
                "/tickets",
                Some(&self.bearer),
                None,
                Some(scale_ticket(
                    &self.scale,
                    "9702",
                    "outbound",
                    25_000,
                    ("0", "Estoque da companhia"),
                    Some(("20", "Compradora")),
                )),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "{outbound}");
        for (participant, body) in [
            (0, json!({ "own_stock": true })),
            (1, json!({ "partner_id": buyer })),
        ] {
            let alias = outbound["data"]["participants"][participant]["alias_id"]
                .as_str()
                .unwrap();
            self.ok(
                "PATCH",
                &format!("/participant-aliases/{alias}"),
                Some(body),
            )
            .await;
        }
        self.to_stock().await;
        let ticket = outbound["data"]["id"].as_str().unwrap().to_string();
        let sales = self.get(&format!("/sales?ticket_id={ticket}")).await;
        Sold {
            sale: sales["data"][0]["id"].as_str().unwrap().to_string(),
            ticket,
            buyer,
            account,
        }
    }

    async fn asked_to_reverse(&self, sold: &Sold) -> Value {
        self.ok(
            "POST",
            &format!("/tickets/{}/revert", sold.ticket),
            Some(json!({ "reason": "Peso errado" })),
        )
        .await;
        self.api.dispatcher.deliver_pending().await;
        self.get(&format!("/tickets/{}", sold.ticket)).await["data"].clone()
    }

    async fn sale_status(&self, sold: &Sold) -> Value {
        self.get(&format!("/sales/{}", sold.sale)).await["data"]["status"].clone()
    }

    async fn stays_until_the_receipt_is_reversed(&self, sold: &Sold, status: &str) {
        let title: Uuid = sqlx::query_scalar(
            "SELECT id FROM finance.titles WHERE kind = 'receivable' AND deleted_at IS NULL",
        )
        .fetch_one(&self.api.pool)
        .await
        .unwrap();
        let receipt = self
            .created(
                "/settlements",
                json!({ "title_id": title, "installment_number": 1, "account_id": sold.account,
                    "amount": 100_000, "settled_on": day(0) }),
            )
            .await;
        let own = self.balance_of(None).await;

        let refused = self.asked_to_reverse(sold).await;

        assert_eq!(refused["stock_status"], "posted", "{refused}");
        assert_eq!(refused["stock_rejection"], "title_has_settlements");
        assert_eq!(
            refused["stock_rejection_title_id"],
            title.to_string().as_str()
        );
        assert_eq!(self.sale_status(sold).await, status);
        assert_eq!(self.balance_of(None).await, own);

        self.ok(
            "DELETE",
            &format!("/settlements/{receipt}"),
            Some(json!({ "reason": "Recebimento devolvido." })),
        )
        .await;
        let undone = self.asked_to_reverse(sold).await;

        assert_eq!(undone["stock_status"], "reverted", "{undone}");
        assert_eq!(undone["stock_rejection_title_id"], Value::Null);
        assert_eq!(self.sale_status(sold).await, "canceled");
        assert_eq!(self.balance_of(None).await, own + LOAD);
    }
}

#[sqlx::test]
async fn a_ticket_whose_sale_was_received_is_reversed_only_after_the_receipt(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let sold = world.sold().await;
    world
        .ok(
            "PATCH",
            &format!("/sales/{}", sold.sale),
            Some(json!({ "price_per_sack": 14_000 })),
        )
        .await;

    world
        .stays_until_the_receipt_is_reversed(&sold, "priced")
        .await;
}

#[sqlx::test]
async fn a_ticket_whose_fixation_was_received_in_part_is_reversed_only_after_the_receipt(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let sold = world.sold().await;
    let contract = world
        .created(
            "/contracts",
            json!({ "kind": "sale", "partner_id": sold.buyer, "product_id": world.soy,
                "harvest_id": world.harvest, "quantity": 3 * LOAD, "delivery_from": day(-10),
                "delivery_until": day(60), "pricing": "to_be_fixed",
                "payment_modality": "on_fixation", "payment_term_days": 0 }),
        )
        .await;
    world
        .ok(
            "PATCH",
            &format!("/sales/{}", sold.sale),
            Some(json!({ "contract_id": contract })),
        )
        .await;
    world
        .created(
            "/fixations",
            json!({ "contract_id": contract, "quantity": LOAD, "price_per_sack": 13_000,
                "fixed_on": day(0) }),
        )
        .await;

    world
        .stays_until_the_receipt_is_reversed(&sold, "priced")
        .await;
}
