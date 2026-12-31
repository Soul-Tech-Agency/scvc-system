//! QA [Backend], #82 S1 (ADR 0031 D1-D3, D6, D7): edge cases of manual
//! movements on a partner's negative balance, black box through the HTTP
//! router with the real dispatcher and Postgres. SQL only reads state.
//!
//! Covered here (beyond Bigorna's `negative_manual`): harvest and "sem safra"
//! as separate balances (AC-8), a non-grain partner product (AC-9), the flag
//! ignored when not needed and the audit mark (AC-6, AC-13), loss unchanged
//! (AC-5), undoing by the opposite movement and the reverse route (AC-10,
//! D7), and concurrent lines on one key (AC-7, D1).

use futures_util::future::join_all;

use super::*;

const A_DOC: &str = "529.982.247-25";
const B_DOC: &str = "111.444.777-35";

impl NegativeStockWorld<'_> {
    /// A partner's soy balance on `harvest` (`None` = "sem safra"), read
    /// straight from the table; a missing row reads as `None`.
    async fn soy_row(&self, owner: Option<&str>, harvest: Option<&str>) -> Option<i64> {
        sqlx::query_scalar(
            "SELECT quantity FROM inventory.stock_balances
             WHERE product_id = $1 AND owner_id IS NOT DISTINCT FROM $2
               AND harvest_id IS NOT DISTINCT FROM $3",
        )
        .bind(self.soy.parse::<Uuid>().unwrap())
        .bind(owner.map(|owner| owner.parse::<Uuid>().unwrap()))
        .bind(harvest.map(|harvest| harvest.parse::<Uuid>().unwrap()))
        .fetch_optional(&self.api.pool)
        .await
        .unwrap()
    }

    async fn soy(&self, owner: Option<&str>, harvest: Option<&str>) -> i64 {
        self.soy_row(owner, harvest).await.unwrap_or_default()
    }

    async fn post(&self, body: Value) -> (StatusCode, Value) {
        self.call("POST", "/movements", Some(body)).await
    }

    async fn created_movement(&self, body: Value) -> Value {
        let (status, answer) = self.post(body).await;
        assert_eq!(status, StatusCode::CREATED, "{answer}");
        answer
    }

    async fn refused_with(&self, body: Value, code: &str) -> Value {
        let (status, answer) = self.post(body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
        assert_eq!(answer["error"]["code"], code, "{answer}");
        answer
    }

    async fn movements(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    async fn balance_rows(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.stock_balances")
            .fetch_one(&self.api.pool)
            .await
            .unwrap()
    }

    /// The `after` of the movement's register audit record.
    async fn audit_after(&self, movement: &Value) -> (String, Value) {
        self.api.dispatcher.deliver_pending().await;
        sqlx::query_as(
            "SELECT actor_kind, after FROM audit.change_records
             WHERE entity = 'movement' AND entity_id = $1
               AND action = 'inventory.movement.register'",
        )
        .bind(
            movement["data"]["id"]
                .as_str()
                .unwrap()
                .parse::<Uuid>()
                .unwrap(),
        )
        .fetch_one(&self.api.pool)
        .await
        .unwrap()
    }

    fn soy_line(&self, owner: Option<&str>, harvest: Option<&str>, quantity: i64) -> Value {
        json!({ "product_id": self.soy, "owner_id": owner, "harvest_id": harvest, "quantity": quantity })
    }

    fn adjust(
        &self,
        direction: &str,
        owner: Option<&str>,
        harvest: Option<&str>,
        quantity: i64,
        confirm: bool,
    ) -> Value {
        json!({ "kind": "adjustment", "direction": direction, "reason": "Contagem", "confirm_negative_balance": confirm, "lines": [self.soy_line(owner, harvest, quantity)] })
    }

    fn correct(
        &self,
        from: (Option<&str>, Option<&str>),
        to: (Option<&str>, Option<&str>),
        quantity: i64,
        confirm: bool,
    ) -> Value {
        json!({ "kind": "transfer", "transfer_purpose": "correction", "reason": "Acerto", "confirm_negative_balance": confirm, "lines": [self.soy_line(from.0, from.1, quantity), self.soy_line(to.0, to.1, quantity)] })
    }

    async fn reverse(&self, movement: &Value) -> (StatusCode, Value) {
        self.call(
            "POST",
            &format!(
                "/movements/{}/reverse",
                movement["data"]["id"].as_str().unwrap()
            ),
            None,
        )
        .await
    }
}

/// AC-8: each harvest and "sem safra" is its own balance; the refusal names
/// the key it refused on and never nets it with the other one.
#[sqlx::test]
async fn qa_ac8_harvest_and_sem_safra_are_separate_balances_and_never_net(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let harvest = world.harvest.clone();
    let h = Some(harvest.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let b = world.producer("Parceiro B", "(14) 98888-7002", B_DOC).await;
    let a = Some(a.as_str());
    // A: -2 t on the harvest, +5 t "sem safra".
    world
        .created_movement(json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [world.soy_line(a, h, 2_000_000)] }))
        .await;
    world
        .created_movement(world.adjust("increase", a, None, 5_000_000, false))
        .await;
    assert_eq!(
        (world.soy(a, h).await, world.soy(a, None).await),
        (-2_000_000, 5_000_000)
    );

    // From the negative harvest balance: asks, on the harvest key, with the
    // harvest's own numbers (not the netted +3 t).
    let refused = world
        .refused_with(
            world.correct((a, h), (Some(&b), h), 1_000_000, false),
            "negative_balance_unconfirmed",
        )
        .await;
    let balance = &refused["error"]["balance"];
    assert_eq!(balance["harvest_id"], harvest.as_str(), "{refused}");
    assert_eq!(balance["current"], -2_000_000, "{refused}");
    assert_eq!(balance["resulting"], -3_000_000, "{refused}");

    // From "sem safra", covered there: registered without a flag, although
    // the harvest balance is negative.
    let covered = world
        .created_movement(world.adjust("decrease", a, None, 1_000_000, false))
        .await;
    assert_eq!(covered["negative_balances"], json!([]), "{covered}");

    // Beyond "sem safra": asks on the "sem safra" key (harvest_id null).
    let refused = world
        .refused_with(
            world.adjust("decrease", a, None, 10_000_000, false),
            "negative_balance_unconfirmed",
        )
        .await;
    let balance = &refused["error"]["balance"];
    assert_eq!(balance["harvest_id"], Value::Null, "{refused}");
    assert_eq!(balance["current"], 4_000_000, "{refused}");
    assert_eq!(balance["resulting"], -6_000_000, "{refused}");

    // A correction between two harvests of the same partner, confirmed.
    let moved = world
        .created_movement(world.correct((a, None), (a, h), 10_000_000, true))
        .await;
    assert_eq!(
        (world.soy(a, None).await, world.soy(a, h).await),
        (-6_000_000, 8_000_000)
    );
    assert_eq!(moved["negative_balances"][0]["harvest_id"], Value::Null);
    assert_eq!(moved["negative_balances"][0]["quantity"], -6_000_000);
}

/// AC-9: a partner's non-grain product follows the same rule; the message
/// says "deste produto"; the key is always "sem safra".
#[sqlx::test]
async fn qa_ac9_a_partner_non_grain_decrease_asks_then_goes_negative(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let diesel = world
        .created("/products", json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }))
        .await;
    let decrease = |confirm: bool| json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "confirm_negative_balance": confirm, "lines": [{ "product_id": diesel, "owner_id": a, "quantity": 7_000 }] });

    let refused = world
        .refused_with(decrease(false), "negative_balance_unconfirmed")
        .await;
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("deste produto"),
        "{refused}"
    );
    let balance = &refused["error"]["balance"];
    assert_eq!(balance["harvest_id"], Value::Null, "{refused}");
    assert_eq!(balance["unit"], "liter", "{refused}");
    assert_eq!(
        (&balance["current"], &balance["resulting"]),
        (&json!(0), &json!(-7_000)),
        "{refused}"
    );

    let out = world.created_movement(decrease(true)).await;
    assert_eq!(out["negative_balances"][0]["quantity"], -7_000, "{out}");
    let row: (i64, i64) = sqlx::query_as(
        "SELECT quantity, value FROM inventory.stock_balances WHERE product_id = $1 AND owner_id = $2",
    )
    .bind(diesel.parse::<Uuid>().unwrap())
    .bind(a.parse::<Uuid>().unwrap())
    .fetch_one(&api.pool)
    .await
    .unwrap();
    assert_eq!(row, (-7_000, 0), "a negative row carries no value");
}

/// AC-6 + AC-13: a flag that is not needed is ignored and not audited; a
/// confirmed negative is audited with the actor and the resulting balance.
#[sqlx::test]
async fn qa_ac6_ac13_the_audit_marks_only_a_confirmation_that_was_used(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let h = world.harvest.clone();
    let h = Some(h.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let b = world.producer("Parceiro B", "(14) 98888-7002", B_DOC).await;
    let a = Some(a.as_str());
    world
        .created_movement(world.adjust("increase", a, h, 1_000_000, false))
        .await;

    let ignored = world
        .created_movement(world.adjust("decrease", a, h, 400_000, true))
        .await;
    assert_eq!(ignored["negative_balances"], json!([]), "{ignored}");
    let (_, after) = world.audit_after(&ignored).await;
    assert!(after.get("negative_balance_confirmed").is_none(), "{after}");
    assert_eq!(after["negative_balances"], json!([]), "{after}");

    // A covered correction with the flag: also not marked.
    let covered = world
        .created_movement(world.correct((a, h), (Some(&b), h), 100_000, true))
        .await;
    let (_, after) = world.audit_after(&covered).await;
    assert!(after.get("negative_balance_confirmed").is_none(), "{after}");

    let used = world
        .created_movement(world.correct((a, h), (Some(&b), h), 1_000_000, true))
        .await;
    let (actor_kind, after) = world.audit_after(&used).await;
    assert_eq!(actor_kind, "user");
    assert_eq!(after["negative_balance_confirmed"], true, "{after}");
    assert_eq!(
        after["negative_balances"][0]["quantity"], -500_000,
        "{after}"
    );
    assert_eq!(world.soy(a, h).await, -500_000);
    assert_eq!(world.soy(Some(&b), h).await, 1_100_000);
}

/// AC-5: a loss keeps refusing a partner, flag or not, now with the balance.
#[sqlx::test]
async fn qa_ac5_a_partner_loss_still_refuses_even_confirmed(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let h = world.harvest.clone();
    let h = Some(h.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let a = Some(a.as_str());
    world
        .created_movement(world.adjust("increase", a, h, 1_000, false))
        .await;
    let before = world.movements().await;

    for confirm in [false, true] {
        let refused = world
            .refused_with(
                json!({ "kind": "loss", "reason": "Quebra", "confirm_negative_balance": confirm, "lines": [world.soy_line(a, h, 2_000)] }),
                "insufficient_stock",
            )
            .await;
        assert_eq!(refused["error"]["message"], "Saldo insuficiente.");
        assert_eq!(refused["error"]["balance"]["current"], 1_000, "{refused}");
        assert_eq!(
            refused["error"]["balance"]["resulting"], -1_000,
            "{refused}"
        );
    }
    assert_eq!(world.movements().await, before);
    assert_eq!(world.soy(a, h).await, 1_000);
}

/// AC-10 / D7: a movement that took a partner below zero is undone by the
/// opposite movement. Since ADR 0032 (manual reversal, 2026-11-19) a manual
/// adjustment is also reversible by the route; a Correction still is not.
#[sqlx::test]
async fn qa_ac10_undo_by_the_opposite_movement_or_by_reversing_the_adjustment(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let h = world.harvest.clone();
    let h = Some(h.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let b = world.producer("Parceiro B", "(14) 98888-7002", B_DOC).await;
    let (a, b) = (Some(a.as_str()), Some(b.as_str()));
    world
        .created_movement(world.adjust("increase", a, h, 1_000_000, false))
        .await;

    // A decrease adjustment that took A below zero is reversed by the route
    // (ADR 0032): 200, the reversal is linked and A's balance is restored.
    let decrease = world
        .created_movement(world.adjust("decrease", a, h, 3_000_000, true))
        .await;
    assert_eq!(world.soy(a, h).await, -2_000_000);
    let (status, reversed) = world.reverse(&decrease).await;
    assert_eq!(status, StatusCode::OK, "{reversed}");
    assert_eq!(reversed["data"]["id"], decrease["data"]["id"], "{reversed}");
    let reversal = reversed["data"]["reversed_by_id"]
        .as_str()
        .unwrap_or_else(|| panic!("reversed_by_id: {reversed}"))
        .to_string();
    let shown = world.get(&format!("/movements/{reversal}")).await;
    assert_eq!(shown["data"]["kind"], "reversal", "{shown}");
    assert_eq!(shown["data"]["lines"][0]["quantity"], 3_000_000, "{shown}");
    assert_eq!(world.soy(a, h).await, 1_000_000);

    // The same decrease again; an increase of the same key and quantity
    // undoes it, no flag.
    let decrease = world
        .created_movement(world.adjust("decrease", a, h, 3_000_000, true))
        .await;
    assert_eq!(world.soy(a, h).await, -2_000_000);
    let reason = format!(
        "Desfaz o movimento {} de 29/09/2026.",
        decrease["data"]["id"].as_str().unwrap()
    );
    let undo = world
        .created_movement(json!({ "kind": "adjustment", "direction": "increase", "reason": reason, "lines": [world.soy_line(a, h, 3_000_000)] }))
        .await;
    assert_eq!(undo["data"]["reason"], reason.as_str(), "{undo}");
    assert_eq!(world.soy(a, h).await, 1_000_000);

    // A Correction A -> B that took A below zero; B still holds it: B -> A
    // needs no flag.
    let correction = world
        .created_movement(world.correct((a, h), (b, h), 3_000_000, true))
        .await;
    let before = world.movements().await;
    let (status, refused) = world.reverse(&correction).await;
    assert!(status.is_client_error(), "{status} {refused}");
    assert_eq!(world.movements().await, before);
    world
        .created_movement(world.correct((b, h), (a, h), 3_000_000, false))
        .await;
    assert_eq!(
        (world.soy(a, h).await, world.soy(b, h).await),
        (1_000_000, 0)
    );

    // Again, but B spent part of it: undoing needs B's confirmation (AC-1).
    world
        .created_movement(world.correct((a, h), (b, h), 3_000_000, true))
        .await;
    world
        .created_movement(world.adjust("decrease", b, h, 2_000_000, false))
        .await;
    let refused = world
        .refused_with(
            world.correct((b, h), (a, h), 3_000_000, false),
            "negative_balance_unconfirmed",
        )
        .await;
    assert_eq!(refused["error"]["balance"]["owner_id"], b.unwrap());
    assert_eq!(refused["error"]["balance"]["current"], 1_000_000);
    assert_eq!(refused["error"]["balance"]["resulting"], -2_000_000);
    world
        .created_movement(world.correct((b, h), (a, h), 3_000_000, true))
        .await;
    assert_eq!(
        (world.soy(a, h).await, world.soy(b, h).await),
        (1_000_000, -2_000_000)
    );

    // A Correction A -> company that took A below zero; the company spent
    // part: undoing from the company's stock needs the confirmation too (AC-4).
    world
        .created_movement(world.correct((a, h), (None, h), 3_000_000, true))
        .await;
    world
        .created_movement(world.adjust("decrease", None, h, 1_000_000, false))
        .await;
    let before = (world.movements().await, world.balance_rows().await);
    let refused = world
        .refused_with(
            world.correct((None, h), (a, h), 3_000_000, false),
            "negative_balance_unconfirmed",
        )
        .await;
    assert_eq!(
        refused["error"]["message"],
        "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo."
    );
    assert_eq!(refused["error"]["balance"]["current"], 2_000_000);
    assert_eq!(refused["error"]["balance"]["resulting"], -1_000_000);
    assert_eq!(
        (world.movements().await, world.balance_rows().await),
        before
    );
    assert_eq!(
        (world.soy(a, h).await, world.soy(None, h).await),
        (-2_000_000, 2_000_000)
    );
}

/// D1 / ALicerce I-1: a refused line writes nothing, also when the partner
/// already has other rows and the refused key has none (no zero row); a
/// refused Correction leaves the destination untouched.
#[sqlx::test]
async fn qa_d1_a_refused_correction_creates_no_row_on_either_side(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let h = world.harvest.clone();
    let h = Some(h.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let b = world.producer("Parceiro B", "(14) 98888-7002", B_DOC).await;
    let (a, b) = (Some(a.as_str()), Some(b.as_str()));
    world
        .created_movement(world.adjust("increase", a, None, 1_000, false))
        .await;
    let before = (world.movements().await, world.balance_rows().await);

    world
        .refused_with(
            world.correct((a, h), (b, h), 5_000, false),
            "negative_balance_unconfirmed",
        )
        .await;
    world
        .refused_with(
            world.correct((None, h), (b, h), 5_000, false),
            "negative_balance_unconfirmed",
        )
        .await;

    assert_eq!(
        (world.movements().await, world.balance_rows().await),
        before
    );
    assert_eq!(world.soy_row(a, h).await, None);
    assert_eq!(world.soy_row(b, h).await, None);
    assert_eq!(world.soy_row(None, h).await, None);
}

/// AC-7 / D1: the decision is taken under the row lock. Parallel confirmed
/// decreases add up exactly; parallel unconfirmed ones on a partner holding
/// 4 units let exactly 4 through and never leave the balance below zero.
#[sqlx::test]
async fn qa_ac7_parallel_lines_on_one_partner_key_add_up(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let h = world.harvest.clone();
    let h = Some(h.as_str());
    let a = world.producer("Parceiro A", "(14) 98888-7001", A_DOC).await;
    let b = world.producer("Parceiro B", "(14) 98888-7002", B_DOC).await;
    let (a, b) = (Some(a.as_str()), Some(b.as_str()));

    let confirmed =
        join_all((0..8).map(|_| world.post(world.adjust("decrease", a, h, 1_000, true)))).await;
    for (status, answer) in &confirmed {
        assert_eq!(*status, StatusCode::CREATED, "{answer}");
    }
    assert_eq!(world.soy(a, h).await, -8_000);

    world
        .created_movement(world.adjust("increase", b, h, 4_000, false))
        .await;
    let unconfirmed = join_all((0..8).map(|index| {
        world.post(if index % 2 == 0 {
            world.adjust("decrease", b, h, 1_000, false)
        } else {
            world.correct((b, h), (a, h), 1_000, false)
        })
    }))
    .await;
    let created = unconfirmed
        .iter()
        .filter(|(status, _)| *status == StatusCode::CREATED)
        .count();
    for (status, answer) in &unconfirmed {
        if *status != StatusCode::CREATED {
            assert_eq!(*status, StatusCode::UNPROCESSABLE_ENTITY, "{answer}");
            assert_eq!(
                answer["error"]["code"], "negative_balance_unconfirmed",
                "{answer}"
            );
            assert!(
                answer["error"]["balance"]["current"].as_i64().unwrap() >= 0,
                "{answer}"
            );
        }
    }
    assert_eq!(created, 4);
    assert_eq!(world.soy(b, h).await, 0);
}

/// Ferrolho S1 M-1 (c5c9d04b): through a connected assistant with a confirmed
/// preview, `confirm_negative_balance` is not honoured on a `Correction` or a
/// decrease (422 `negative_balance_unconfirmed`, nothing written); a manual
/// exit keeps today's confirmation. The same member on the screen may confirm.
#[sqlx::test]
async fn qa_m1_an_assistant_connection_cannot_confirm_a_correction_or_decrease(pool: PgPool) {
    let Connected {
        api,
        session,
        company,
        access,
    } = connect_assistant_with(pool, "full").await;
    let screen = |method: &'static str, path: &'static str, body: Value| {
        let (api, session, company) = (&api, session.clone(), company.clone());
        async move {
            api.call(method, path, Some(&session), Some(&company), Some(body))
                .await
        }
    };
    let (status, _, diesel) = screen(
        "POST",
        "/products",
        json!({ "name": "Diesel S10", "category": "fuel", "subcategory": "diesel_s10", "unit": "liter" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{diesel}");
    let diesel = diesel["data"]["id"].as_str().unwrap().to_string();
    let partner = |name: &str, phone: &str, document: &str| json!({ "name": name, "phone": phone, "document": document, "types": ["producer"] });
    let (status, _, a) = screen(
        "POST",
        "/partners",
        partner("Parceiro A", "(14) 98888-7001", A_DOC),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{a}");
    let a = a["data"]["id"].as_str().unwrap().to_string();
    let (status, _, b) = screen(
        "POST",
        "/partners",
        partner("Parceiro B", "(14) 98888-7002", B_DOC),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{b}");
    let b = b["data"]["id"].as_str().unwrap().to_string();
    let line = |owner: &str, quantity: i64| json!({ "product_id": diesel, "owner_id": owner, "quantity": quantity });
    let decrease = json!({ "kind": "adjustment", "direction": "decrease", "reason": "Contagem", "confirm_negative_balance": true, "lines": [line(&a, 1_000)] });
    let correction = json!({ "kind": "transfer", "transfer_purpose": "correction", "confirm_negative_balance": true, "lines": [line(&a, 1_000), line(&b, 1_000)] });
    let exit =
        json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [line(&a, 1_000)] });
    let quantity = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(sum(quantity), 0)::bigint FROM inventory.stock_balances WHERE owner_id = $1",
        )
        .bind(a.parse::<Uuid>().unwrap())
        .fetch_one(&api.pool)
        .await
        .unwrap()
    };
    let movements = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM inventory.movements")
            .fetch_one(&api.pool)
            .await
            .unwrap()
    };

    for body in [decrease.clone(), correction.clone()] {
        let (status, refused) = confirmed_send(&api, &access, "POST", "/movements", body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
        assert_eq!(
            refused["error"]["code"], "negative_balance_unconfirmed",
            "{refused}"
        );
        assert_eq!(
            refused["error"]["balance"]["owner_id"],
            a.as_str(),
            "{refused}"
        );
    }
    assert_eq!((movements().await, quantity().await), (0, 0));

    let (status, out) = confirmed_send(&api, &access, "POST", "/movements", exit).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(quantity().await, -1_000);

    let (status, _, out) = screen("POST", "/movements", decrease).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    let (status, _, out) = screen("POST", "/movements", correction).await;
    assert_eq!(status, StatusCode::CREATED, "{out}");
    assert_eq!(quantity().await, -3_000);
}
