//! The company's grain that left without a buyer, over HTTP: the reason given when its sale is
//! canceled, the list, and the correction.

use super::*;

const WHY: &str = "Festa da comunidade";

impl Api {
    async fn canceled(&self, sacks_count: i64, body: Option<Value>) -> MovementRegistered {
        let exit = MovementRegistered {
            source_ticket_id: Some(self.ticket),
            ..self.exit_to(None, sacks_count)
        };
        let sale = self.sale_of(&exit).await;
        self.ok(Method::POST, &format!("/sales/{sale}/cancel"), body)
            .await;
        exit
    }

    async fn withdrawn(&self, exit: &MovementRegistered) -> Value {
        let uri = format!("/company-withdrawals?movement_id={}", exit.movement_id);
        self.ok(Method::GET, &uri, None).await["data"][0].clone()
    }

    async fn read_as(&self, actor: Actor, uri: &str) -> Value {
        let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let response = self.router.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    fn donation(&self) -> Value {
        json!({ "purpose": "donation", "reason": WHY, "recipient_id": self.producer })
    }
}

#[sqlx::test(migrations = false)]
async fn a_canceled_sale_takes_why_the_grain_left_and_works_without_it(pool: PgPool) {
    let api = api(&pool).await;
    api.members.set(api.company_id, api.user_id, "Maria");

    for body in [None, Some(Value::Null), Some(json!({}))] {
        let exit = api.canceled(10, body).await;
        let waiting = api.withdrawn(&exit).await;
        assert_eq!(waiting["status"], "waiting");
        for empty in ["purpose", "reason", "recipient_id", "answered_at"] {
            assert_eq!(waiting[empty], Value::Null, "{empty}");
        }
    }
    let exit = api.canceled(40, Some(api.donation())).await;

    let row = api.withdrawn(&exit).await;
    assert!(row["answered_at"].is_string());
    assert_eq!(
        row,
        json!({
            "id": row["id"], "movement_id": exit.movement_id, "ticket_id": api.ticket,
            "ticket_scale_code": "000123", "product_id": api.soybean, "product_name": "Soja",
            "harvest_id": api.harvest, "harvest_name": "Soja 2025/26", "quantity": 40 * SACK,
            "withdrawn_on": "2026-03-10", "status": "answered", "purpose": "donation",
            "reason": WHY, "recipient_id": api.producer, "recipient_name": "João da Silva",
            "answered_by_name": "Maria", "answered_at": row["answered_at"],
            "can_become_sale": false, "cost": null, "version": 0
        })
    );
    let all = api.ok(Method::GET, "/company-withdrawals", None).await;
    assert_eq!(all["meta"]["total"], 4);
    assert_eq!(
        all["meta"]["totals"],
        json!({ "quantity": 70 * SACK, "cost": null, "quantity_without_cost": 70 * SACK })
    );
    let bills = api.ok(Method::GET, "/titles", None).await;
    assert_eq!(bills["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn a_cancel_with_a_wrong_body_leaves_the_sale_as_it_was(pool: PgPool) {
    let api = api(&pool).await;
    let sale = api.sale_of(&api.exit_to(None, 10)).await;
    let uri = format!("/sales/{sale}/cancel");

    for (body, status, code, field) in [
        (
            json!({ "motivo": WHY }),
            StatusCode::BAD_REQUEST,
            "bad_request",
            Value::Null,
        ),
        (
            json!({ "reason": WHY }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            json!("purpose"),
        ),
        (
            json!({ "purpose": "sample" }),
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid",
            json!("reason"),
        ),
        (
            json!({ "purpose": "sample", "reason": WHY, "recipient_id": Uuid::now_v7() }),
            StatusCode::NOT_FOUND,
            "not_found",
            Value::Null,
        ),
    ] {
        let (answered, refusal) = api.owner(Method::POST, &uri, Some(body)).await;
        assert_eq!(answered, status, "{refusal}");
        assert_eq!(refusal["error"]["code"], code);
        assert_eq!(refusal["error"]["field"], field);
    }

    assert_eq!(api.summary(&sale).await.0, "pending");
    let none = api.ok(Method::GET, "/company-withdrawals", None).await;
    assert_eq!(none["meta"]["total"], 0);
}

#[sqlx::test(migrations = false)]
async fn an_answer_is_corrected_by_its_version_in_its_own_company_only(pool: PgPool) {
    let api = api(&pool).await;
    let exit = api.canceled(10, None).await;
    let waiting = api.withdrawn(&exit).await;
    let uri = format!("/company-withdrawals/{}", id(&waiting));
    let mut body = api.donation();
    body["version"] = waiting["version"].clone();
    let stranger = api.another_company();

    assert_eq!(
        stranger
            .error(Method::PATCH, &uri, Some(body.clone()))
            .await,
        (StatusCode::NOT_FOUND, "not_found".to_string())
    );
    let theirs = stranger.ok(Method::GET, "/company-withdrawals", None).await;
    assert_eq!(theirs["meta"]["total"], 0);

    let answered = api.ok(Method::PATCH, &uri, Some(body.clone())).await;

    assert_eq!(answered["data"], api.withdrawn(&exit).await);
    assert_eq!(answered["data"]["version"], 1);
    assert_eq!(
        api.error(Method::PATCH, &uri, Some(body)).await,
        (StatusCode::CONFLICT, "conflict".to_string())
    );
    assert_eq!(
        api.error(Method::PATCH, &uri, Some(api.donation())).await,
        (StatusCode::BAD_REQUEST, "bad_request".to_string())
    );
}

#[sqlx::test(migrations = false)]
async fn a_key_and_the_assistant_never_read_who_received_the_grain_nor_why(pool: PgPool) {
    let api = api(&pool).await;
    api.members.set(api.company_id, api.user_id, "Maria");
    api.canceled(10, Some(api.donation())).await;
    let granted: BTreeSet<String> = ["sale:read".to_string()].into();
    let key = Actor::integration(None, Uuid::now_v7(), api.company_id, granted.clone());
    let assistant = Actor::user(None, api.user_id, api.company_id, true, granted)
        .with_assistant_connection(Uuid::now_v7());

    for actor in [key, assistant] {
        let list = api.read_as(actor, "/company-withdrawals").await;
        let row = &list["data"][0];
        assert_eq!(row["purpose"], "donation");
        assert!(row["answered_at"].is_string());
        for hidden in [
            "reason",
            "recipient_id",
            "recipient_name",
            "answered_by_name",
        ] {
            assert_eq!(row[hidden], Value::Null, "{hidden}");
        }
    }
}
