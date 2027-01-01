//! Item 15: who can pay a balance in both companies doesn't pay one side alone, once
//! `ONE_SIDE_REFUSED_ACTIVE`; the cases that still pay one side do.
use chrono::Duration;

use super::*;
use crate::infra::http::intercompany_both_sides::OneSideSwitch;

const ONE_SIDE: &str = "settlement_one_side_only";
const CLERK: [&str; 3] = ["settlement:create", "account:read", "title:read"];

impl World {
    async fn as_actor(
        &self,
        actor: Actor,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json")
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
            .unwrap();
        request.extensions_mut().insert(actor.caller().clone());
        request.extensions_mut().insert(actor);
        let router = self.titles.clone().layer(Extension(OneSideSwitch(true)));
        let response = router.oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    /// An ordinary payment of 30 of the actor's side, with what `extra` changes.
    async fn pay_alone(&self, actor: Actor, extra: Value) -> (StatusCode, Value) {
        let company_id = actor.company_id();
        let mut body = json!({
            "title_id": self.title_of(company_id),
            "installment_number": 1,
            "amount": 30,
            "settled_on": today().to_string(),
        });
        let changed = body.as_object_mut().unwrap();
        changed.extend(extra.as_object().unwrap().clone());
        if !changed.contains_key("account_id") {
            let unique = Uuid::now_v7().simple().to_string();
            let letters = unique.chars().map(|digit| match digit {
                '0'..='9' => char::from(digit as u8 - b'0' + b'g'),
                letter => letter,
            });
            let name = format!("Banco {}", letters.collect::<String>());
            let account = self.api.account(company_id, &name, "2026-01-01").await;
            changed.insert("account_id".to_string(), json!(account));
        }
        self.as_actor(actor, Method::POST, "/settlements", Some(body))
            .await
    }

    async fn paid_alone(&self, actor: Actor, extra: Value) -> Value {
        let (status, body) = self.pay_alone(actor, extra.clone()).await;
        assert_eq!(status, StatusCode::CREATED, "{extra}: {body}");
        body["data"].clone()
    }

    async fn refused_alone(&self, actor: Actor, extra: Value, expected: &str) -> String {
        let settled = self.api.rows().await.settlements;
        let (status, body) = self.pay_alone(actor, extra).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(code(&body), expected, "{body}");
        assert_eq!(self.api.rows().await.settlements, settled);
        body["error"]["message"].as_str().unwrap().to_string()
    }

    async fn told(&self, actor: Actor) -> Value {
        let uri = format!("/titles/{}", self.title_of(actor.company_id()));
        let (status, body) = self.as_actor(actor, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        body["data"]["one_side_settlement"].clone()
    }

    fn clerk(&self, company_id: Uuid) -> Actor {
        self.api.actor(company_id, Who::Member(&CLERK))
    }
}

#[sqlx::test(migrations = false)]
async fn who_can_pay_both_sides_pays_one_alone_only_with_the_switch_off(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;

    for company_id in [api.grain, api.farm] {
        assert_eq!(world.told(world.owner(company_id)).await, "refused");
        for settled_on in [today(), today() - Duration::days(2)] {
            let dated = json!({ "settled_on": settled_on.to_string() });
            world
                .refused_alone(world.owner(company_id), dated, ONE_SIDE)
                .await;
        }
    }
    assert_eq!(world.open().await, [OWED, OWED]);

    let title = world.title(api.grain).await;
    assert!(title.get("one_side_settlement").is_none(), "{title}");
    world.settle(api.grain, 30).await;
    assert_eq!(world.open().await, [OWED - 30, OWED]);
}

#[sqlx::test(migrations = false)]
async fn who_cannot_pay_in_the_other_company_pays_the_own_side(pool: PgPool) {
    let world = World::new(&pool).await;
    let clerk = world.clerk(world.api.grain);

    assert_eq!(world.told(clerk.clone()).await, "alone");
    world.paid_alone(clerk, json!({})).await;

    assert_eq!(world.open().await, [OWED - 30, OWED]);
}

#[sqlx::test(migrations = false)]
async fn different_amounts_are_levelled_by_paying_one_side(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    world.settle(api.grain, 60).await;

    for left in [30, 0] {
        assert_eq!(world.told(world.owner(api.grain)).await, "alone");
        assert_eq!(world.told(world.owner(api.farm)).await, "alone");
        world.paid_alone(world.owner(api.farm), json!({})).await;
        assert_eq!(world.open().await, [OWED - 60, OWED - 60 + left]);
    }

    assert_eq!(world.told(world.owner(api.farm)).await, "refused");
    world
        .refused_alone(world.owner(api.farm), json!({}), ONE_SIDE)
        .await;
}

#[sqlx::test(migrations = false)]
async fn interest_a_discount_and_a_credit_card_go_on_one_side(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let card = api.credit_card(api.grain).await;

    for extra in [
        json!({ "interest": 5 }),
        json!({ "discount": 5 }),
        json!({ "account_id": card.account_id, "card_id": card.id }),
    ] {
        world
            .refused_alone(world.owner(api.grain), json!({}), ONE_SIDE)
            .await;
        world.paid_alone(world.owner(api.grain), extra).await;
        world.paid_alone(world.owner(api.farm), json!({})).await;
    }

    assert_eq!(world.open().await, [OWED - 90, OWED - 90]);
}

#[sqlx::test(migrations = false)]
async fn one_side_goes_alone_while_the_other_company_has_only_a_credit_card(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    assert_eq!(world.told(world.owner(api.farm)).await, "alone");
    let offered = async || world.title(api.farm).await["can_settle_both_sides"].clone();
    assert_eq!(offered().await, false);
    api.account(api.grain, "Banco", "2026-01-01").await;
    assert_eq!(offered().await, true);
    let card = api.credit_card(api.grain).await;
    sqlx::query(
        "UPDATE finance.accounts SET deleted_at = now() WHERE company_id = $1 AND id <> $2",
    )
    .bind(api.grain)
    .bind(card.account_id)
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(world.told(world.owner(api.farm)).await, "alone");
    assert_eq!(offered().await, false);
    world.paid_alone(world.owner(api.farm), json!({})).await;

    assert_eq!(world.open().await, [OWED, OWED - 30]);
}

#[sqlx::test(migrations = false)]
async fn a_date_before_every_opening_of_the_other_company_goes_on_one_side(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let opened = today() - Duration::days(1);
    api.account(api.grain, "Banco novo", &opened.to_string())
        .await;
    let on = |days| json!({ "settled_on": (opened - Duration::days(days)).to_string() });

    assert_eq!(world.told(world.owner(api.farm)).await, "refused");
    world
        .refused_alone(world.owner(api.farm), on(0), ONE_SIDE)
        .await;
    world.paid_alone(world.owner(api.farm), on(1)).await;

    assert_eq!(world.open().await, [OWED, OWED - 30]);
}

#[sqlx::test(migrations = false)]
async fn a_date_before_every_opening_of_the_own_company_is_refused_for_the_date(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let opened = today() - Duration::days(1);
    let own = api
        .account(api.grain, "Banco novo", &opened.to_string())
        .await;
    let before = (opened - Duration::days(1)).to_string();

    let extra = json!({ "account_id": own, "settled_on": before });
    world
        .refused_alone(world.owner(api.grain), extra, "invalid")
        .await;
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_in_the_other_company_is_named_only_to_who_can_pay_there(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    world.close_month(api.farm).await;

    let message = world
        .refused_alone(world.owner(api.grain), json!({}), "period_closed")
        .await;
    assert!(message.contains("Fazenda São Carlos"), "{message}");

    world.paid_alone(world.clerk(api.grain), json!({})).await;
}

#[sqlx::test(migrations = false)]
async fn the_side_left_by_a_purge_is_paid_alone_with_the_same_answer(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    api.purge(api.farm).await;

    assert_eq!(world.told(world.owner(api.grain)).await, "alone");
    world.paid_alone(world.owner(api.grain), json!({})).await;

    let left = world.title(api.grain).await["open_amount"].clone();
    assert_eq!(left, OWED - 30);
}

#[sqlx::test(migrations = false)]
async fn a_key_and_the_assistant_never_pay_a_balance_between_companies(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let assistant = world
        .owner(api.grain)
        .with_assistant_connection(Uuid::now_v7());

    for differs in [false, true] {
        if differs {
            world.settle(api.grain, 30).await;
        }
        for actor in [api.actor(api.grain, Who::Key), assistant.clone()] {
            world.refused_alone(actor, json!({}), ONE_SIDE).await;
        }
    }
    assert_eq!(world.told(assistant).await, "refused");
}

#[sqlx::test(migrations = false)]
async fn an_old_payment_of_one_side_is_still_undone_alone(pool: PgPool) {
    let world = World::new(&pool).await;
    let api = &world.api;
    let paid = world.paid_alone(world.clerk(api.grain), json!({})).await;

    let (status, body) = world
        .as_actor(
            world.owner(api.grain),
            Method::DELETE,
            &format!("/settlements/{}", id(&paid["id"])),
            Some(json!({ "reason": UNDO })),
        )
        .await;

    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(world.open().await, [OWED, OWED]);
}
