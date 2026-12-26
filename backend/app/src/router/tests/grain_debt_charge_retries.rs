use super::*;

const SACK: i64 = 60_000;

impl NegativeStockWorld<'_> {
    async fn partner_in_debt(&self, quantity: i64) -> String {
        let partner = self
            .producer("P1", "(14) 98888-7777", "111.444.777-35")
            .await;
        for body in [
            json!({ "kind": "entry", "lines": [{ "product_id": self.soy, "harvest_id": self.harvest, "quantity": quantity }] }),
            json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{ "product_id": self.soy, "owner_id": partner, "harvest_id": self.harvest, "quantity": quantity }] }),
        ] {
            self.created("/movements", body).await;
        }
        partner
    }

    async fn charge(&self, partner: &str, key: Option<Uuid>, open: i64) -> (StatusCode, Value) {
        let body = json!({
            "owner_id": partner, "product_id": self.soy, "harvest_id": self.harvest,
            "quantity": 100 * SACK, "price_per_sack": 6_000, "expected_open_quantity": open,
            "confirmed": true
        });
        let mut request = Request::builder()
            .method("POST")
            .uri("/grain-debts/charge")
            .header("origin", "https://app.example.com")
            .header("content-type", "application/json")
            .header("cookie", format!("session={}", self.token))
            .header("x-company-id", &self.company);
        if let Some(key) = key {
            request = request.header("idempotency-key", key.to_string());
        }
        let request = request.body(Body::from(body.to_string())).unwrap();
        let response = self.api.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn open_debt(&self, partner: &str) -> i64 {
        let debts = self.get("/grain-debts").await;
        debts["data"]
            .as_array()
            .unwrap()
            .iter()
            .find(|debt| debt["owner_id"] == partner)
            .map_or(0, |debt| debt["open_quantity"].as_i64().unwrap())
    }

    /// The receivables, what they add up to, and the transfers the charges created.
    async fn charged(&self) -> (i64, i64, i64) {
        self.api.dispatcher.deliver_pending().await;
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.titles WHERE kind = 'receivable'),
                    (SELECT COALESCE(sum(i.amount), 0)::bigint FROM finance.titles t
                     JOIN finance.installments i ON i.title_id = t.id
                     WHERE t.kind = 'receivable'),
                    (SELECT count(*) FROM inventory.movements WHERE origin = 'grain_debt')",
        )
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }
}

/// The owner charges part of a debt, the answer is lost, the window closes and the list shows a
/// smaller debt; charging again from there must find the first charge.
#[sqlx::test]
async fn a_partial_charge_sent_again_after_a_lost_answer_is_one_receivable(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let partner = world.partner_in_debt(300 * SACK).await;
    let key = Some(Uuid::now_v7());
    let open = world.open_debt(&partner).await;
    let (first, answer) = world.charge(&partner, key, open).await;
    assert_eq!(first, StatusCode::CREATED, "{answer}");
    assert_eq!(world.charged().await, (1, 600_000, 1));

    let left = world.open_debt(&partner).await;
    let (again, refused) = world.charge(&partner, key, left).await;

    assert_eq!(left, 200 * SACK);
    assert_eq!(world.charged().await, (1, 600_000, 1));
    assert_eq!(world.open_debt(&partner).await, left);
    assert_eq!(again, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(refused["error"]["code"], "idempotency_key_reused");
}
