//! EST-18 (user, 2026-12-29): the withdrawal fee pays only for the grain that was the producer's.
//! The stock measures it and `finance` charges it: black box through the router and the dispatcher
//! with both, because a measure lost between them would silently charge the whole load.
use super::*;

const SACK: i64 = 60_000;
const FEE: i64 = 200;

async fn producer_with_400_sacks(world: &NegativeStockWorld<'_>) -> String {
    let (status, settings) = world
        .call(
            "PATCH",
            "/finance/settings",
            Some(json!({ "drying_cleaning_fee_per_sack": FEE })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    let producer = world
        .producer("João", "(14) 98888-7777", "529.982.247-25")
        .await;
    world
        .ticket("9801", "inbound", 39_000, ("15", "João", &producer))
        .await;
    world.to_stock().await;
    assert_eq!(world.balance_of(Some(&producer)).await, 400 * SACK);
    producer
}

/// The only withdrawal in force and its open bill charge the fee on `charged` sacks.
async fn charges(world: &NegativeStockWorld<'_>, charged: i64, to_buy: i64) {
    let withdrawals = world.get("/withdrawals?status=priced").await;
    assert_eq!(withdrawals["meta"]["total"], 1, "{withdrawals}");
    let withdrawal = &withdrawals["data"][0];
    assert_eq!(
        withdrawal["charged_quantity"],
        charged * SACK,
        "{withdrawal}"
    );
    assert_eq!(
        withdrawal["uncovered_quantity"],
        to_buy * SACK,
        "{withdrawal}"
    );
    assert_eq!(
        withdrawal["charge"],
        json!({ "fee_per_sack": FEE, "value": charged * FEE })
    );
    let bills = world.get("/titles?origin=withdrawal&status=open").await;
    assert_eq!(bills["meta"]["total"], 1, "{bills}");
    assert_eq!(bills["data"][0]["id"], withdrawal["title_id"], "{bills}");
    assert_eq!(bills["data"][0]["amount"], charged * FEE, "{bills}");
}

#[sqlx::test]
async fn a_manual_exit_beyond_the_balance_charges_only_the_grain_that_was_his(pool: PgPool) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let producer = producer_with_400_sacks(&world).await;

    world
        .created(
            "/movements",
            json!({ "kind": "exit", "confirm_negative_balance": true, "lines": [{
                "product_id": world.soy, "owner_id": producer, "harvest_id": world.harvest,
                "quantity": 500 * SACK
            }] }),
        )
        .await;
    api.dispatcher.deliver_pending().await;

    charges(&world, 400, 100).await;
}

#[sqlx::test]
async fn a_ticket_undone_corrected_and_posted_again_charges_what_the_new_exit_took_of_his(
    pool: PgPool,
) {
    let api = Running::start(pool).await;
    let world = NegativeStockWorld::new(&api).await;
    let producer = producer_with_400_sacks(&world).await;
    let ticket = world
        .ticket("9802", "outbound", 45_000, ("15", "João", &producer))
        .await;
    world.to_stock().await;
    charges(&world, 400, 100).await;

    for (gross, charged, to_buy) in [(44_400, 400, 90), (36_000, 350, 0)] {
        for (method, path, body) in [
            (
                "POST",
                format!("/tickets/{ticket}/revert"),
                json!({ "reason": "Peso errado" }),
            ),
            (
                "PATCH",
                format!("/tickets/{ticket}"),
                json!({ "reason": "Peso errado", "gross_weight_kg": gross }),
            ),
            ("POST", format!("/tickets/{ticket}/repost"), json!({})),
        ] {
            let (status, answer) = world.call(method, &path, Some(body)).await;
            assert_eq!(status, StatusCode::OK, "{method} {path} {answer}");
            api.dispatcher.deliver_pending().await;
        }
        charges(&world, charged, to_buy).await;
    }
    let undone = world.get("/titles?origin=withdrawal&status=reversed").await;
    assert_eq!(undone["meta"]["total"], 2, "{undone}");
}
