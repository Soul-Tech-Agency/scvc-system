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

/// K-14: the purge at the holder's request reaches the waiver and its copies in the audit.
#[sqlx::test]
async fn a_purged_partner_leaves_no_typed_reason_of_his_waivers(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let partner = world.partner_in_debt(300 * SACK).await;
    let waive = json!({
        "owner_id": partner, "product_id": world.soy, "harvest_id": world.harvest,
        "quantity": 300 * SACK, "expected_open_quantity": 300 * SACK,
        "reason": "Acerto falado com o produtor"
    });
    let (status, first) = world
        .call("POST", "/grain-debts/waive", Some(waive.clone()))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{first}");
    let undo = format!(
        "/grain-debts/waivers/{}/reverse",
        first["data"]["action_id"].as_str().unwrap()
    );
    let why = json!({ "reason": "Acerto falado de novo" });
    let (status, undone) = world.call("POST", &undo, Some(why)).await;
    assert_eq!(status, StatusCode::OK, "{undone}");
    let (status, again) = world.call("POST", "/grain-debts/waive", Some(waive)).await;
    assert_eq!(status, StatusCode::CREATED, "{again}");
    api.dispatcher.deliver_pending().await;
    let typed = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit.change_records
             WHERE before::text LIKE '%Acerto falado%' OR after::text LIKE '%Acerto falado%'",
        )
        .fetch_one(&api.pool)
        .await
        .unwrap()
    };
    assert_eq!(typed().await, 3);

    let (status, purged) = world
        .call("POST", &format!("/partners/{partner}/purge"), None)
        .await;
    assert_eq!(status, StatusCode::OK, "{purged}");
    api.dispatcher.deliver_pending().await;

    let history = world.get("/grain-debts/history").await;
    let entries = history["data"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    for entry in entries {
        assert_eq!(entry["reason"], "Removido a pedido do titular");
        assert_eq!(entry["quantity"], 300 * SACK);
    }
    assert_eq!(
        entries[1]["reversed"]["reason"],
        "Removido a pedido do titular"
    );
    assert_eq!(typed().await, 0);
    let counts: Vec<Value> = sqlx::query_scalar(
        "SELECT after FROM audit.change_records WHERE action = 'inventory.partner_purged'",
    )
    .fetch_all(&api.pool)
    .await
    .unwrap();
    assert_eq!(counts, [json!({ "grain_debt_waivers": 2 })]);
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

/// The stock asks before it undoes a charge: a bill that can still be born would come with the
/// grain already back.
#[sqlx::test]
async fn the_undo_of_a_charge_knows_whether_its_bill_can_still_be_born(pool: PgPool) {
    use inventory::{UnappliedCharge, UndoCheck};

    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let partner = world.partner_in_debt(100 * SACK).await;
    api.dispatcher.deliver_pending().await;
    let (status, answer) = world.charge(&partner, None, 100 * SACK).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let charge: Uuid =
        sqlx::query_scalar("SELECT id FROM inventory.movements WHERE origin = 'grain_debt'")
            .fetch_one(&api.pool)
            .await
            .unwrap();
    let company: Uuid = world.company.parse().unwrap();
    let guard = crate::adapters::FinanceUndoGuard::new(api.pool.clone());
    let ask = |company: Uuid| guard.unapplied_charge(company, charge);
    let run = |sql: &'static str| sqlx::query(sql).execute(&api.pool);

    assert_eq!(ask(company).await.unwrap(), Some(UnappliedCharge::Waiting));
    assert_eq!(ask(Uuid::now_v7()).await.unwrap(), None);
    let of_another = guard.unapplied_charge(company, Uuid::now_v7()).await;
    assert_eq!(of_another.unwrap(), None);

    run("UPDATE outbox.events SET attempts = 10, failed_at = now()
         WHERE event_type = 'MovementRegistered'")
    .await
    .unwrap();
    assert_eq!(ask(company).await.unwrap(), Some(UnappliedCharge::GaveUp));

    run("CREATE TABLE public.kept AS
         SELECT * FROM outbox.events WHERE event_type = 'MovementRegistered'")
    .await
    .unwrap();
    run("DELETE FROM outbox.events WHERE event_type = 'MovementRegistered'")
        .await
        .unwrap();
    assert_eq!(ask(company).await.unwrap(), None);

    run("UPDATE public.kept SET attempts = 0, failed_at = NULL")
        .await
        .unwrap();
    run("INSERT INTO outbox.events SELECT * FROM public.kept")
        .await
        .unwrap();
    assert_eq!(world.charged().await, (1, 600_000, 1));
    assert_eq!(ask(company).await.unwrap(), None);

    run("INSERT INTO outbox.events SELECT * FROM public.kept")
        .await
        .unwrap();
    assert_eq!(ask(company).await.unwrap(), None);

    api.pool.close().await;
    assert!(ask(company).await.is_err());
}
