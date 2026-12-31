#![allow(clippy::panic)]

use std::time::Duration;

use serde_json::{Value, json};
use tokio::time::Instant;

use super::*;
use crate::application::evaluation::reader::CALL_LIMIT;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::ports::finance_figures::{InterestAndDiscounts, OpenContracts, Position};
use crate::application::usecases::fixtures::{
    SACK, World, card, compared, formatted, function, harvest, layout, metric, op, today, used,
};
use crate::enterprise::value_objects::month_window::MonthWindow;
use crate::enterprise::value_objects::ready_chart::ChartPeriod;

const MERCHANT: CompanyKind = CompanyKind::GrainMerchant;

async fn values_as(
    world: &World,
    actor: &Actor,
    kind: CompanyKind,
    cards: &[Value],
) -> Vec<CardValue> {
    let session = world.sources.open(shared_kernel::now()).await.unwrap();
    let mut reader = SourceReader::new(session, actor.company_id(), today(), Instant::now());
    let stored = layout(cards);
    let ids: Vec<Uuid> = stored.cards().iter().map(Card::id).collect();
    evaluate(&mut reader, actor, kind, &ids, &stored.board()).await
}

async fn state(world: &World, card: Value) -> CardState {
    values_as(world, &world.owner(), MERCHANT, &[card])
        .await
        .remove(0)
        .state
}

async fn value(world: &World, formula: Value) -> String {
    match state(world, card(formula.clone())).await {
        CardState::Ok {
            shown: Shown::Value(value),
            ..
        } => value,
        other => panic!("{formula}: {other:?}"),
    }
}

fn cash() -> Value {
    metric("finance.account_balance", json!({}))
}

#[tokio::test]
async fn each_metric_reads_its_figure_in_its_unit() {
    let world = World::new();
    let soy = json!({ "product_id": world.soy, "harvest": world.soy_harvest });
    let by_product = json!({ "product_id": world.soy });
    for (formula, expected) in [
        (cash(), "1000.00"),
        (
            metric(
                "finance.account_balance",
                json!({ "account_id": world.account }),
            ),
            "1000.00",
        ),
        (metric("finance.receivable_open", json!({})), "500.00"),
        (metric("finance.payable_open", json!({})), "300.55"),
        (metric("finance.receivable_overdue", json!({})), "120.00"),
        (metric("finance.payable_overdue", json!({})), "77.00"),
        (metric("finance.cards_owed", json!({})), "0.00"),
        (metric("inventory.negative_count", json!({})), "3"),
        (metric("finance.unsigned_contracts", json!({})), "2"),
        (
            metric("finance.contracts_to_deliver", soy.clone()),
            "150.00",
        ),
        (metric("finance.contracts_to_receive", soy.clone()), "10.00"),
        (metric("finance.position_bought", soy.clone()), "200.00"),
        (metric("finance.position_sold", soy.clone()), "150.00"),
        (metric("finance.position_uncovered", soy.clone()), "40.00"),
        (metric("finance.average_purchase_price", soy), "123.45"),
        (metric("finance.receiving_capacity", json!({})), "9876.54"),
        (
            metric("finance.receiving_capacity", by_product.clone()),
            "75.00",
        ),
        (metric("finance.board_price", by_product), "130.50"),
        (
            world.stock(world.soy, json!({ "harvest": world.old_soy_harvest })),
            "7.00",
        ),
        (
            world.stock(
                world.soy,
                json!({ "harvest": world.soy_harvest, "unit": "t" }),
            ),
            "6.00",
        ),
        (
            world.stock(
                world.soy,
                json!({ "harvest": world.soy_harvest, "unit": "kg" }),
            ),
            "6000",
        ),
        (world.stock(world.diesel, json!({})), "1.50"),
        (world.stock(world.fertilizer, json!({})), "2500.00"),
        (world.stock(world.tarp, json!({})), "12.00"),
    ] {
        assert_eq!(value(&world, formula.clone()).await, expected, "{formula}");
    }
}

#[tokio::test]
async fn the_due_date_and_today_reach_the_titles() {
    let world = World::new();
    for (days, receivable, payable) in [(0, "200.00", "77.00"), (1, "200.00", "300.55")] {
        let until = json!({ "due_until": today() + chrono::Days::new(days) });
        for (id, expected) in [
            ("finance.receivable_open", receivable),
            ("finance.payable_open", payable),
        ] {
            assert_eq!(value(&world, metric(id, until.clone())).await, expected);
        }
    }
}

#[tokio::test]
async fn the_stock_is_the_chosen_owners() {
    let world = World::new();
    for (owner, expected) in [("company", "100.00"), ("third_parties", "40.00")] {
        let formula = world.stock(
            world.soy,
            json!({ "harvest": world.soy_harvest, "owner": owner }),
        );
        assert_eq!(value(&world, formula).await, expected, "{owner}");
    }
}

#[tokio::test]
async fn a_formula_is_exact_and_rounded_once() {
    let world = World::new();
    let projected = op(
        "sub",
        &[
            op(
                "add",
                &[cash(), metric("finance.receivable_open", json!({}))],
            ),
            metric("finance.payable_open", json!({})),
        ],
    );
    let third = op("div", &[cash(), json!({ "const": "3" })]);

    assert_eq!(value(&world, projected).await, "1199.45");
    assert_eq!(value(&world, third.clone()).await, "333.33");
    assert_eq!(
        value(&world, op("mul", &[third, json!({ "const": "3" })])).await,
        "1000.00"
    );
}

#[tokio::test]
async fn a_division_by_zero_and_a_number_too_large_are_states() {
    let world = World::new();
    let huge = json!({ "const": "9999999999999" });
    let zero = json!({ "const": "0" });

    assert_eq!(
        state(&world, card(op("div", &[cash(), zero]))).await,
        CardState::DivisionByZero
    );
    assert_eq!(
        state(&world, card(op("mul", &[huge.clone(), huge.clone(), huge]))).await,
        CardState::TooLarge
    );
}

#[tokio::test]
async fn different_units_are_warned_about_and_still_answered() {
    let world = World::new();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));

    let CardState::Ok {
        shown, mixed_units, ..
    } = state(&world, card(op("add", &[cash(), soy]))).await
    else {
        panic!("not ok");
    };

    assert!(matches!(shown, Shown::Value(value) if value.starts_with("1100")));
    assert_eq!(mixed_units, [Unit::Brl, Unit::Sack]);
}

#[tokio::test]
async fn a_one_leaf_card_has_a_line_per_harvest_in_progress() {
    let world = World::new();
    for (format, expected) in [("auto", ["20.00", "5.00"]), ("integer", ["20", "5"])] {
        let value = values_as(
            &world,
            &world.owner(),
            MERCHANT,
            &[formatted(
                format,
                world.stock(world.corn, json!({ "harvest": "current" })),
            )],
        )
        .await
        .remove(0);

        let CardState::Ok {
            shown: Shown::Lines(lines),
            unit,
            ..
        } = value.state
        else {
            panic!("{:?}", value.state);
        };
        assert_eq!(unit, Unit::Sack);
        let names: Vec<&str> = lines.iter().map(|line| &*line.harvest.name).collect();
        assert_eq!(names, ["Milho verão", "Milho sem tipo"]);
        let shown: Vec<&str> = lines.iter().map(|line| &*line.value).collect();
        assert_eq!(shown, expected);
        assert_eq!(value.harvests.len(), 2);
    }
}

#[tokio::test]
async fn a_type_picks_the_harvest_and_none_is_the_untyped_one() {
    let world = World::new();
    for (season, expected) in [("first", "20.00"), ("none", "5.00")] {
        let formula = world.stock(
            world.corn,
            json!({ "harvest": "current", "season": season }),
        );
        assert_eq!(value(&world, formula).await, expected);
    }
    assert_eq!(
        state(
            &world,
            card(world.stock(world.corn, json!({ "season": "second" })))
        )
        .await,
        CardState::NoCurrentHarvest
    );
}

#[tokio::test]
async fn a_formula_lists_every_current_harvest_it_used() {
    let world = World::new();
    let formula = op(
        "add",
        &[
            world.stock(world.soy, json!({ "season": "first" })),
            world.stock(world.corn, json!({ "season": "none" })),
            world.stock(world.soy, json!({ "harvest": world.old_soy_harvest })),
        ],
    );

    let answer = values_as(&world, &world.owner(), MERCHANT, &[card(formula)])
        .await
        .remove(0);

    let names: Vec<&str> = answer.harvests.iter().map(|used| &*used.name).collect();
    assert_eq!(names, ["Soja atual", "Milho sem tipo"]);
    assert!(matches!(
        answer.state,
        CardState::Ok { shown: Shown::Value(value), .. } if value == "112.00"
    ));
}

#[tokio::test]
async fn no_harvest_in_progress_makes_the_whole_card_so() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.harvests.retain(|harvest| harvest.crop == "corn"));

    let line = world.stock(world.soy, json!({}));
    let formula = op(
        "add",
        &[cash(), world.stock(world.soy, json!({ "season": "first" }))],
    );

    assert_eq!(state(&world, card(line)).await, CardState::NoCurrentHarvest);
    assert_eq!(
        state(&world, card(formula)).await,
        CardState::NoCurrentHarvest
    );
}

#[tokio::test]
async fn a_card_with_bills_has_no_balance_and_its_debt_is_a_figure_of_its_own() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.cards_with_bills.insert(world.account);
        figures.cards_owed = 12_345;
    });
    let of_card = metric(
        "finance.account_balance",
        json!({ "account_id": world.account }),
    );
    let has_bills = CardState::Unavailable(Unavailable::CardHasBills);

    assert_eq!(state(&world, card(of_card.clone())).await, has_bills);
    let formula = op("add", &[metric("finance.payable_open", json!({})), of_card]);
    assert_eq!(state(&world, card(formula)).await, has_bills);
    let owed = metric("finance.cards_owed", json!({}));
    assert_eq!(value(&world, owed).await, "123.45");
}

#[tokio::test]
async fn the_interest_and_the_discounts_are_of_this_month_and_one_read() {
    let world = World::new();
    let this_month = MonthWindow::of(today(), ChartPeriod::ThisMonth);
    let last_month = MonthWindow::of(today(), ChartPeriod::LastMonth);
    let of = |interest_paid| InterestAndDiscounts {
        interest_paid,
        interest_received: 2_050,
        discount_obtained: 300,
        discount_given: 45,
    };
    world.sources.change(|figures| {
        figures.interest_and_discounts = [
            ((this_month, true), of(1_600)),
            ((this_month, false), of(700)),
            ((last_month, true), of(9_999)),
        ]
        .into();
    });
    let cards = [
        "finance.interest_paid",
        "finance.interest_received",
        "finance.discount_obtained",
        "finance.discount_given",
    ]
    .map(|id| card(metric(id, json!({}))));

    let read = async |actor: Actor| -> Vec<(String, bool)> {
        values_as(&world, &actor, MERCHANT, &cards)
            .await
            .into_iter()
            .map(|answer| match answer.state {
                CardState::Ok {
                    shown: Shown::Value(value),
                    ..
                } => (value, answer.payroll_hidden),
                other => panic!("{other:?}"),
            })
            .collect()
    };
    let shown =
        |values: [(&str, bool); 4]| values.map(|(value, hidden)| (value.to_owned(), hidden));

    let whole = [
        ("16.00", false),
        ("20.50", false),
        ("3.00", false),
        ("0.45", false),
    ];
    assert_eq!(read(world.owner()).await, shown(whole));
    assert_eq!(world.sources.calls(), ["interest_and_discounts"]);
    for payroll in ["payroll:read", "payroll_summary:read"] {
        let member = world.member(&["finance_report:read", payroll]);
        assert_eq!(read(member).await, shown(whole));
    }
    assert_eq!(
        read(world.member(&["finance_report:read"])).await,
        shown([
            ("7.00", true),
            ("20.50", false),
            ("3.00", true),
            ("0.45", false),
        ])
    );
}

#[tokio::test]
async fn an_id_that_is_not_in_the_company_is_unavailable_and_never_zero() {
    let world = World::new();
    let foreign = harvest("Outra", "soybean", None, 1, 1);
    let not_found = CardState::Unavailable(Unavailable::NotFound);
    for formula in [
        metric(
            "finance.account_balance",
            json!({ "account_id": Uuid::now_v7() }),
        ),
        world.stock(Uuid::now_v7(), json!({})),
        world.stock(world.soy, json!({ "harvest": foreign.id })),
        world.stock(world.soy, json!({ "harvest": world.corn_first })),
    ] {
        assert_eq!(
            state(&world, card(formula.clone())).await,
            not_found,
            "{formula}"
        );
    }
    let stock_calls = world.sources.calls();
    assert!(!stock_calls.contains(&"stock"), "{stock_calls:?}");
}

#[tokio::test]
async fn another_company_reads_nothing_of_this_one() {
    let world = World::new();
    let stranger = Actor::user(
        None,
        world.user_id,
        Uuid::now_v7(),
        true,
        Default::default(),
    );

    let answers = values_as(
        &world,
        &stranger,
        MERCHANT,
        &[
            card(world.stock(world.soy, json!({}))),
            card(metric(
                "finance.board_price",
                json!({ "product_id": world.soy }),
            )),
        ],
    )
    .await;

    for answer in answers {
        assert_eq!(answer.state, CardState::Unavailable(Unavailable::NotFound));
    }
}

#[tokio::test]
async fn a_missing_board_price_names_the_product_that_has_none() {
    let world = World::new();
    let no_price = |id| CardState::Unavailable(Unavailable::NoBoardPrice(id));
    let capacity = |params| card(metric("finance.receiving_capacity", params));
    let corn = json!({ "product_id": world.corn });

    assert_eq!(
        state(&world, card(metric("finance.board_price", corn.clone()))).await,
        no_price(Some(world.corn))
    );
    assert_eq!(
        state(&world, capacity(corn)).await,
        no_price(Some(world.corn))
    );
    world.sources.change(|figures| {
        figures.capacity.total = None;
        figures.capacity.per_product.clear();
    });
    for params in [json!({}), json!({ "product_id": world.soy })] {
        assert_eq!(
            state(&world, capacity(params)).await,
            no_price(Some(world.corn))
        );
    }

    let first = Uuid::from_u128(1);
    for missing in [[world.corn, first], [first, world.corn]] {
        world
            .sources
            .change(|figures| figures.capacity.missing_board_prices = missing.to_vec());
        assert_eq!(
            state(&world, capacity(json!({}))).await,
            no_price(Some(first))
        );
    }
}

#[tokio::test]
async fn a_metric_the_kind_does_not_have_is_not_served() {
    let world = World::new();
    let position = metric(
        "finance.position_bought",
        json!({ "product_id": world.soy, "harvest": world.soy_harvest }),
    );

    let answer = values_as(&world, &world.owner(), CompanyKind::Farm, &[card(position)])
        .await
        .remove(0);

    assert_eq!(answer.state, CardState::Unavailable(Unavailable::NotServed));
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn a_leaf_without_permission_hides_the_card_and_calls_no_source() {
    let world = World::new();
    let actor = world.member(&["title:read"]);
    let mixed = op(
        "add",
        &[
            metric("finance.receivable_open", json!({})),
            world.stock(Uuid::now_v7(), json!({})),
        ],
    );

    let answers = values_as(&world, &actor, MERCHANT, &[card(cash()), card(mixed)]).await;

    for answer in answers {
        assert_eq!(answer.state, CardState::NoPermission);
        assert!(answer.harvests.is_empty());
    }
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn the_first_state_in_the_order_wins() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("account_balance");
    });
    let no_harvest = world.stock(world.corn, json!({ "season": "third" }));
    let removed = world.stock(Uuid::now_v7(), json!({}));
    let zero = op("div", &[json!({ "const": "1" }), json!({ "const": "0" })]);

    assert_eq!(
        state(
            &world,
            card(op("add", &[no_harvest.clone(), cash(), removed]))
        )
        .await,
        CardState::Unavailable(Unavailable::NotFound)
    );
    assert_eq!(
        state(&world, card(op("add", &[no_harvest.clone(), cash()]))).await,
        CardState::Failed(Failure::Source)
    );
    assert_eq!(
        state(&world, card(op("add", &[zero, no_harvest]))).await,
        CardState::NoCurrentHarvest
    );
}

#[tokio::test]
async fn a_failing_source_fails_only_its_cards() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("titles_totals");
    });

    let answers = values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[
            card(metric("finance.receivable_open", json!({}))),
            card(cash()),
        ],
    )
    .await;

    assert_eq!(answers[0].state, CardState::Failed(Failure::Source));
    assert!(matches!(answers[1].state, CardState::Ok { .. }));
}

#[tokio::test]
async fn leaves_one_query_answers_share_one_call() {
    let world = World::new();
    let by_harvest = |id: &str| {
        card(metric(
            id,
            json!({ "product_id": world.soy, "harvest": world.soy_harvest }),
        ))
    };

    values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[
            card(cash()),
            card(op("add", &[cash(), cash()])),
            card(metric("finance.receivable_open", json!({}))),
            card(metric("finance.payable_overdue", json!({}))),
            by_harvest("finance.position_bought"),
            by_harvest("finance.position_sold"),
            by_harvest("finance.average_purchase_price"),
        ],
    )
    .await;

    assert_eq!(
        world.sources.calls(),
        [
            "products",
            "harvests",
            "account_balance",
            "titles_totals",
            "positions"
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_cards_past_the_deadline_fail_and_the_others_answer() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.slow.extend([
            ("titles_totals", Duration::from_secs(60)),
            ("unsigned_contracts", Duration::from_secs(7)),
            ("negative_balances", Duration::from_secs(60)),
        ]);
    });

    let answers = values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[
            card(cash()),
            card(metric("finance.receivable_open", json!({}))),
            card(metric("finance.unsigned_contracts", json!({}))),
            card(metric("inventory.negative_count", json!({}))),
            card(metric("finance.receiving_capacity", json!({}))),
        ],
    )
    .await;

    assert!(matches!(answers[0].state, CardState::Ok { .. }));
    assert_eq!(answers[1].state, CardState::Failed(Failure::Source));
    assert!(matches!(answers[2].state, CardState::Ok { .. }));
    assert_eq!(answers[3].state, CardState::Failed(Failure::Source));
    assert_eq!(answers[4].state, CardState::Failed(Failure::Deadline));
    assert_eq!(
        world.sources.read(|figures| figures.limits.clone()),
        [
            CALL_LIMIT,
            CALL_LIMIT,
            CALL_LIMIT,
            Duration::from_secs(5),
            Duration::from_secs(5)
        ]
    );
}

#[tokio::test]
async fn the_negative_balances_are_counted_without_the_closed_harvests() {
    let world = World::new();
    let closed = world.old_soy_harvest;
    world
        .sources
        .change(|figures| figures.closed_harvests = vec![closed]);

    assert_eq!(
        value(&world, metric("inventory.negative_count", json!({}))).await,
        "3"
    );

    assert_eq!(
        world
            .sources
            .read(|figures| figures.harvests_left_out.clone()),
        [closed]
    );
}

#[tokio::test]
async fn an_average_with_nothing_priced_says_which_side_has_no_price() {
    let world = World::new();
    world
        .sources
        .change(|figures| figures.positions.values_mut().for_each(without_price));
    for (id, reason) in [
        (
            "finance.average_purchase_price",
            Unavailable::NoPricedPurchase,
        ),
        ("finance.average_sale_price", Unavailable::NoPricedSale),
    ] {
        for (product, harvest) in [
            (world.soy, json!(world.soy_harvest)),
            (world.soy, json!("current")),
            (world.corn, json!("current")),
        ] {
            let average = metric(id, json!({ "product_id": product, "harvest": harvest }));
            assert_eq!(
                state(&world, card(average)).await,
                CardState::Unavailable(reason),
                "{id}"
            );
        }
        let typed = metric(id, json!({ "product_id": world.soy, "season": "first" }));
        assert_eq!(
            state(&world, card(op("add", &[cash(), typed]))).await,
            CardState::Unavailable(reason)
        );
    }
}

fn without_price(position: &mut Position) {
    for side in [&mut position.bought, &mut position.sold] {
        side.priced_quantity = 0;
        side.priced_value = 0;
    }
}

#[tokio::test]
async fn an_average_lists_only_the_harvests_with_a_price() {
    let world = World::new();
    world.sources.change(|figures| {
        let priced = figures.positions[&(world.soy_harvest, world.soy)];
        let mut unpriced = priced;
        without_price(&mut unpriced);
        figures
            .positions
            .insert((world.corn_first, world.corn), unpriced);
        figures
            .positions
            .insert((world.corn_untyped, world.corn), priced);
    });
    let average = metric(
        "finance.average_purchase_price",
        json!({ "product_id": world.corn, "harvest": "current" }),
    );

    let CardState::Ok {
        shown: Shown::Lines(lines),
        ..
    } = state(&world, card(average)).await
    else {
        panic!("not lines");
    };

    let shown: Vec<(&str, &str)> = lines
        .iter()
        .map(|line| (&*line.harvest.name, &*line.value))
        .collect();
    assert_eq!(shown, [("Milho sem tipo", "123.45")]);
}

#[tokio::test]
async fn the_third_parties_stock_fails_without_the_shareholders() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("shareholder_ids");
    });
    let stock = |owner: &str| {
        card(world.stock(
            world.soy,
            json!({ "harvest": world.soy_harvest, "owner": owner }),
        ))
    };
    let diesel = card(world.stock(world.diesel, json!({ "owner": "third_parties" })));

    let answers = values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[stock("third_parties"), diesel, stock("company")],
    )
    .await;

    assert_eq!(answers[0].state, CardState::Failed(Failure::Source));
    assert_eq!(answers[1].state, CardState::Failed(Failure::Source));
    assert!(matches!(answers[2].state, CardState::Ok { .. }));
    assert_eq!(
        world.sources.calls(),
        ["products", "harvests", "shareholder_ids", "stock"]
    );
}

#[tokio::test]
async fn the_shareholders_are_read_once_and_only_for_the_third_parties() {
    let world = World::new();
    let stock = |harvest: Uuid, owner: &str| {
        card(world.stock(world.soy, json!({ "harvest": harvest, "owner": owner })))
    };

    values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[stock(world.soy_harvest, "company")],
    )
    .await;
    assert!(!world.sources.calls().contains(&"shareholder_ids"));

    values_as(
        &world,
        &world.owner(),
        MERCHANT,
        &[
            stock(world.soy_harvest, "third_parties"),
            stock(world.old_soy_harvest, "third_parties"),
        ],
    )
    .await;
    let calls = world.sources.calls();
    assert_eq!(count(&calls, "shareholder_ids"), 1);
    assert_eq!(count(&calls, "stock"), 3);
}

fn count(calls: &[&str], source: &str) -> usize {
    calls.iter().filter(|call| **call == source).count()
}

#[tokio::test]
async fn contracts_and_positions_of_every_harvest_come_in_one_call_each() {
    let world = World::new();
    world.sources.change(|figures| {
        for (harvest, product, sacks) in [
            (world.old_soy_harvest, world.soy, 9),
            (world.corn_first, world.corn, 8),
            (world.corn_untyped, world.corn, 6),
        ] {
            let traded = Traded {
                quantity: sacks * SACK,
                ..Traded::default()
            };
            figures.contracts.insert(
                (harvest, product),
                OpenContracts {
                    to_deliver: sacks * SACK,
                    ..OpenContracts::default()
                },
            );
            figures.positions.insert(
                (harvest, product),
                Position {
                    bought: traded,
                    sold: traded,
                },
            );
        }
    });
    let ids = ["finance.contracts_to_deliver", "finance.position_sold"];
    let cards: Vec<Value> = ids
        .iter()
        .flat_map(|id| {
            [
                json!({ "product_id": world.soy, "harvest": world.old_soy_harvest }),
                json!({ "product_id": world.soy, "harvest": "current" }),
                json!({ "product_id": world.corn, "harvest": "current" }),
            ]
            .map(|params| card(metric(id, params)))
        })
        .collect();

    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    let shown: Vec<Vec<String>> = answers
        .into_iter()
        .map(|answer| match answer.state {
            CardState::Ok {
                shown: Shown::Value(value),
                ..
            } => vec![value],
            CardState::Ok {
                shown: Shown::Lines(lines),
                ..
            } => lines.into_iter().map(|line| line.value).collect(),
            other => panic!("{other:?}"),
        })
        .collect();
    let expected = [vec!["9.00"], vec!["150.00"], vec!["8.00", "6.00"]];
    assert_eq!(shown, [expected.clone(), expected].concat());
    let calls = world.sources.calls();
    assert_eq!(count(&calls, "open_contracts"), 1);
    assert_eq!(count(&calls, "positions"), 1);
}

#[tokio::test]
async fn a_figure_that_leaves_a_contract_by_value_out_says_so() {
    let world = World::new();
    world.sources.change(|figures| {
        for (harvest, delivers) in [(world.old_soy_harvest, true), (world.soy_harvest, false)] {
            let open = figures.contracts.entry((harvest, world.soy)).or_default();
            open.to_deliver_by_value = delivers;
            open.to_receive_by_value = !delivers;
        }
    });
    let of = |id: &str, harvest: Value| {
        metric(id, json!({ "product_id": world.soy, "harvest": harvest }))
    };
    let delivers = |harvest: Value| of("finance.contracts_to_deliver", harvest);
    let (old, current) = (json!(world.old_soy_harvest), json!(world.soy_harvest));
    let cards = [
        (delivers(old.clone()), true),
        (delivers(current.clone()), false),
        (of("finance.contracts_to_receive", old.clone()), false),
        (of("finance.contracts_to_receive", current.clone()), true),
        (of("finance.contracts_to_receive", json!("current")), true),
        (of("finance.position_uncovered", old.clone()), true),
        (of("finance.position_uncovered", current.clone()), true),
        (of("finance.position_sold", current.clone()), false),
        (op("add", &[cash(), delivers(old)]), true),
        (
            op("div", &[delivers(current.clone()), delivers(current)]),
            false,
        ),
    ];
    let expected: Vec<bool> = cards.iter().map(|(_, left_out)| *left_out).collect();
    let cards = cards.map(|(formula, _)| card(formula));

    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    let left_out: Vec<bool> = answers
        .iter()
        .map(|answer| answer.by_value_left_out)
        .collect();
    assert_eq!(left_out, expected);
    assert_eq!(count(&world.sources.calls(), "open_contracts"), 1);
}

#[tokio::test]
async fn a_percent_multiplies_a_ratio_by_100() {
    let world = World::new();
    let ratio = op("div", &[metric("finance.payable_open", json!({})), cash()]);

    assert!(matches!(
        state(&world, formatted("percent", ratio)).await,
        CardState::Ok { shown: Shown::Value(value), .. } if value.starts_with("30.")
    ));
}

#[test]
fn the_sack_is_60_kilograms() {
    assert_eq!(GRAMS_PER_SACK, SACK);
}

fn fixed(text: &str) -> Value {
    json!({ "const": text })
}

#[tokio::test]
async fn the_functions_answer_the_values_a_member_expects() {
    let world = World::new();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let [zero, one, two] = ["0", "1", "2"].map(fixed);
    let ratio = op("div", &[cash(), zero.clone()]);
    for (formula, expected) in [
        (
            function("sum", &[one.clone(), two.clone(), fixed("3")]),
            "6.0000",
        ),
        (function("avg", &[two.clone(), fixed("4")]), "3.0000"),
        (
            function(
                "if",
                &[
                    compared("gt", &fixed("5"), &fixed("3")),
                    fixed("10"),
                    fixed("20"),
                ],
            ),
            "10.0000",
        ),
        (function("round", &[fixed("2.345"), two]), "2.3500"),
        (function("abs", &[fixed("-7")]), "7.0000"),
        (function("max", &[cash(), zero.clone()]), "1000.00"),
        (function("min", &[cash(), zero.clone()]), "0.00"),
        (
            function(
                "if",
                &[
                    compared("gt", &soy, &fixed("1000")),
                    one.clone(),
                    zero.clone(),
                ],
            ),
            "0.0000",
        ),
        (
            function(
                "if",
                &[compared("ge", &soy, &fixed("100")), one, zero.clone()],
            ),
            "1.0000",
        ),
        (function("if_error", &[ratio, zero]), "0.00"),
        (
            op(
                "mul",
                &[
                    function("round", &[op("div", &[cash(), fixed("3")]), fixed("0")]),
                    fixed("3"),
                ],
            ),
            "999.00",
        ),
    ] {
        assert_eq!(value(&world, formula.clone()).await, expected, "{formula}");
    }
}

#[tokio::test]
async fn the_unit_of_a_function_comes_from_its_shape() {
    let world = World::new();
    let money = cash();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let count = metric("inventory.negative_count", json!({}));
    let price = op("div", &[money.clone(), soy.clone()]);
    let k = fixed("1");
    let args = |values: &[&Value]| values.iter().copied().cloned().collect::<Vec<_>>();
    let choice = |left: &Value, right: &Value, then: &Value, otherwise: &Value| {
        function(
            "if",
            &args(&[&compared("gt", left, right), then, otherwise]),
        )
    };
    let two_units = vec![Unit::Brl, Unit::Sack];
    for (formula, unit, mixed) in [
        (function("sum", &args(&[&money, &money])), Unit::Brl, vec![]),
        (
            function("sum", &args(&[&money, &soy])),
            Unit::None,
            two_units.clone(),
        ),
        (
            function("sum", &args(&[&money, &k])),
            Unit::None,
            vec![Unit::Brl, Unit::None],
        ),
        (function("avg", &args(&[&soy, &soy])), Unit::Sack, vec![]),
        (
            function("avg", &args(&[&k, &soy])),
            Unit::None,
            vec![Unit::None, Unit::Sack],
        ),
        (function("min", &args(&[&money, &k])), Unit::Brl, vec![]),
        (function("max", &args(&[&k, &soy, &k])), Unit::Sack, vec![]),
        (function("max", &args(&[&k, &count])), Unit::Count, vec![]),
        (function("max", &args(&[&k, &k])), Unit::None, vec![]),
        (
            function("max", &args(&[&money, &k, &soy])),
            Unit::None,
            two_units.clone(),
        ),
        (
            function("min", &args(&[&money, &price])),
            Unit::None,
            vec![Unit::Brl, Unit::BrlPerSack],
        ),
        (choice(&soy, &k, &k, &k), Unit::None, vec![]),
        (choice(&soy, &k, &money, &k), Unit::Brl, vec![]),
        (choice(&k, &k, &k, &soy), Unit::Sack, vec![]),
        (choice(&k, &k, &money, &soy), Unit::None, two_units.clone()),
        (
            choice(&money, &soy, &money, &money),
            Unit::Brl,
            two_units.clone(),
        ),
        (choice(&money, &soy, &k, &k), Unit::None, two_units.clone()),
        (
            function("max", &args(&[&money, &choice(&soy, &k, &k, &k)])),
            Unit::Brl,
            vec![],
        ),
        (
            choice(
                &soy,
                &k,
                &money,
                &choice(&soy, &k, &k, &choice(&soy, &k, &k, &k)),
            ),
            Unit::Brl,
            vec![],
        ),
        (
            function("max", &args(&[&money, &choice(&money, &soy, &k, &k)])),
            Unit::Brl,
            two_units.clone(),
        ),
        (
            function(
                "min",
                &args(&[
                    &money,
                    &function(
                        "round",
                        &args(&[&op("mul", &args(&[&k, &choice(&soy, &k, &k, &k)])), &k]),
                    ),
                    &function(
                        "if_error",
                        &args(&[&function("abs", &args(&[&choice(&soy, &k, &k, &k)])), &k]),
                    ),
                ]),
            ),
            Unit::Brl,
            vec![],
        ),
        (
            choice(&money, &choice(&soy, &k, &k, &k), &k, &k),
            Unit::None,
            vec![],
        ),
        (
            function("max", &args(&[&money, &choice(&k, &k, &k, &soy)])),
            Unit::None,
            two_units.clone(),
        ),
        (
            op("add", &args(&[&money, &choice(&soy, &k, &k, &k)])),
            Unit::None,
            vec![Unit::Brl, Unit::None],
        ),
        (
            function("if_error", &args(&[&price, &k])),
            Unit::BrlPerSack,
            vec![],
        ),
        (
            function("if_error", &args(&[&money, &soy])),
            Unit::None,
            two_units.clone(),
        ),
        (function("abs", &args(&[&money])), Unit::Brl, vec![]),
        (function("round", &args(&[&soy, &k])), Unit::Sack, vec![]),
        (
            function("abs", &args(&[&function("sum", &args(&[&money, &soy]))])),
            Unit::None,
            two_units,
        ),
    ] {
        let CardState::Ok {
            unit: answered,
            mixed_units,
            ..
        } = state(&world, card(formula.clone())).await
        else {
            panic!("{formula}");
        };
        assert_eq!((answered, mixed_units), (unit, mixed), "{formula}");
    }
}

#[tokio::test]
async fn the_warning_of_a_choice_does_not_follow_the_side_chosen() {
    let world = World::new();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    for (left, right, expected) in [("1", "2", "1000"), ("2", "1", "100")] {
        let condition = compared("lt", &fixed(left), &fixed(right));
        let formula = function("if", &[condition, cash(), soy.clone()]);

        let CardState::Ok {
            shown: Shown::Value(value),
            unit,
            mixed_units,
        } = state(&world, card(formula)).await
        else {
            panic!("not ok");
        };

        assert_eq!(value, format!("{expected}.0000"));
        assert_eq!(unit, Unit::None);
        assert_eq!(mixed_units, [Unit::Brl, Unit::Sack]);
    }
}

fn with_the_figure_everywhere(figure: &Value) -> Vec<Value> {
    let k = fixed("1");
    let zero = fixed("0");
    let always = compared("eq", &k, &k);
    let never = compared("ne", &k, &k);
    let mut formulas: Vec<Value> = ["sum", "avg", "min", "max"]
        .into_iter()
        .map(|name| function(name, &[k.clone(), figure.clone()]))
        .collect();
    formulas.extend([
        function("if", &[compared("eq", figure, &k), k.clone(), k.clone()]),
        function("if", &[compared("eq", &k, figure), k.clone(), k.clone()]),
        function("if", &[always.clone(), figure.clone(), k.clone()]),
        function("if", &[never.clone(), figure.clone(), k.clone()]),
        function("if", &[always, k.clone(), figure.clone()]),
        function("if", &[never, k.clone(), figure.clone()]),
        function("if_error", &[figure.clone(), k.clone()]),
        function("if_error", &[k.clone(), figure.clone()]),
        function("if_error", &[op("div", &[figure.clone(), zero]), k.clone()]),
        function("abs", std::slice::from_ref(figure)),
        function("round", &[figure.clone(), k.clone()]),
    ]);
    let inside = function(
        "if_error",
        &[function("abs", std::slice::from_ref(figure)), k.clone()],
    );
    formulas.push(function("max", &[k, inside]));
    formulas
}

#[tokio::test]
async fn a_hidden_figure_anywhere_in_a_function_hides_the_card_and_calls_no_source() {
    let world = World::new();
    let actor = world.member(&["title:read"]);
    let cards: Vec<Value> = with_the_figure_everywhere(&cash())
        .into_iter()
        .map(card)
        .collect();

    let answers = values_as(&world, &actor, MERCHANT, &cards).await;

    for (answer, card) in answers.iter().zip(&cards) {
        assert_eq!(answer.state, CardState::NoPermission, "{card}");
        assert!(answer.harvests.is_empty());
    }
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn a_missing_figure_anywhere_in_a_function_gives_the_card_its_state() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("account_balance");
    });
    for (figure, expected) in [
        (
            world.stock(Uuid::now_v7(), json!({})),
            CardState::Unavailable(Unavailable::NotFound),
        ),
        (cash(), CardState::Failed(Failure::Source)),
        (
            world.stock(world.corn, json!({ "season": "third" })),
            CardState::NoCurrentHarvest,
        ),
    ] {
        for formula in with_the_figure_everywhere(&figure) {
            assert_eq!(
                state(&world, card(formula.clone())).await,
                expected,
                "{formula}"
            );
        }
    }
}

#[tokio::test]
async fn a_choice_of_fixed_numbers_beside_a_balance_is_in_money() {
    let world = World::new();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    for (limit, expected) in [("1000", "1000.00"), ("50", "50000.00")] {
        let condition = compared("gt", &soy, &fixed(limit));
        let tier = function("if", &[condition, fixed("50000"), fixed("0")]);

        assert_eq!(
            state(&world, card(function("max", &[cash(), tier]))).await,
            CardState::Ok {
                shown: Shown::Value(expected.to_string()),
                unit: Unit::Brl,
                mixed_units: vec![],
            }
        );
    }
}

/// The state of the first card, among the others.
async fn first_state(world: &World, cards: &[Value]) -> CardState {
    values_as(world, &world.owner(), MERCHANT, cards)
        .await
        .remove(0)
        .state
}

#[tokio::test]
async fn a_card_uses_the_exact_value_of_another_before_its_rounding_and_its_format() {
    let world = World::new();
    let receivable = metric("finance.receivable_open", json!({}));
    let payable = metric("finance.payable_open", json!({}));
    let projected = card(op(
        "sub",
        &[op("add", &[cash(), receivable.clone()]), payable],
    ));
    let third = formatted("integer", op("div", &[cash(), fixed("3")]));
    let share = formatted("percent", op("div", &[receivable, cash()]));
    for (other, formula, expected) in [
        (&projected, used(&projected), "1199.45"),
        (
            &projected,
            op("div", &[used(&projected), fixed("2")]),
            "599.73",
        ),
        (&third, op("mul", &[used(&third), fixed("3")]), "1000.00"),
        (
            &third,
            function("round", &[used(&third), fixed("1")]),
            "333.30",
        ),
        (&share, op("mul", &[used(&share), cash()]), "500.00"),
    ] {
        let CardState::Ok {
            shown,
            unit,
            mixed_units,
        } = first_state(&world, &[card(formula.clone()), other.clone()]).await
        else {
            panic!("{formula}");
        };
        assert_eq!(shown, Shown::Value(expected.to_string()), "{formula}");
        assert_eq!((unit, mixed_units), (Unit::Brl, vec![]), "{formula}");
    }
}

#[tokio::test]
async fn the_unit_and_the_warning_come_through_the_used_card() {
    let world = World::new();
    let soy = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let goal = card(fixed("1000"));
    let stock = card(soy.clone());
    let price = card(op("div", &[cash(), soy.clone()]));
    let mixed = card(op("add", &[cash(), soy.clone()]));
    let two_units = vec![Unit::Brl, Unit::Sack];
    for (other, formula, unit, warned) in [
        (&stock, used(&stock), Unit::Sack, vec![]),
        (&price, used(&price), Unit::BrlPerSack, vec![]),
        (&price, op("mul", &[used(&price), soy]), Unit::Brl, vec![]),
        (
            &goal,
            function("max", &[cash(), used(&goal)]),
            Unit::Brl,
            vec![],
        ),
        (
            &goal,
            op("add", &[cash(), used(&goal)]),
            Unit::None,
            vec![Unit::Brl, Unit::None],
        ),
        (
            &stock,
            op("add", &[cash(), used(&stock)]),
            Unit::None,
            two_units.clone(),
        ),
        (
            &mixed,
            function("abs", &[used(&mixed)]),
            Unit::None,
            two_units,
        ),
    ] {
        let CardState::Ok {
            unit: answered,
            mixed_units,
            ..
        } = first_state(&world, &[card(formula.clone()), other.clone()]).await
        else {
            panic!("{formula}");
        };
        assert_eq!((answered, mixed_units), (unit, warned), "{formula}");
    }
}

#[tokio::test]
async fn the_state_of_the_used_card_passes_on_wherever_it_is_used() {
    let world = World::new();
    world.sources.change(|figures| {
        figures.failing.insert("account_balance");
    });
    for (figure, expected) in [
        (
            world.stock(Uuid::now_v7(), json!({})),
            CardState::Unavailable(Unavailable::NotFound),
        ),
        (cash(), CardState::Failed(Failure::Source)),
        (
            world.stock(world.corn, json!({ "season": "third" })),
            CardState::NoCurrentHarvest,
        ),
    ] {
        let source = card(figure);
        let between = card(op("mul", &[used(&source), fixed("2")]));
        for formula in with_the_figure_everywhere(&used(&between)) {
            let cards = [card(formula.clone()), between.clone(), source.clone()];
            assert_eq!(first_state(&world, &cards).await, expected, "{formula}");
        }
    }
}

#[tokio::test]
async fn an_arithmetic_problem_of_the_used_card_is_the_one_of_the_card_that_uses_it() {
    let world = World::new();
    let zero = card(op("div", &[cash(), fixed("0")]));
    let huge = card(op("mul", &vec![fixed("9999999999999"); 3]));

    for (other, expected) in [
        (&zero, CardState::DivisionByZero),
        (&huge, CardState::TooLarge),
    ] {
        let cards = [card(used(other)), other.clone()];
        assert_eq!(first_state(&world, &cards).await, expected);
    }
    let fallback = card(function("if_error", &[used(&zero), fixed("7")]));
    assert_eq!(
        first_state(&world, &[fallback, zero]).await,
        CardState::Ok {
            shown: Shown::Value("7.00".to_string()),
            unit: Unit::Brl,
            mixed_units: vec![],
        }
    );
}

#[tokio::test]
async fn a_figure_hidden_in_a_used_card_hides_every_card_that_uses_it() {
    let world = World::new();
    let actor = world.member(&["title:read"]);
    let source = card(cash());
    let between = card(op("mul", &[used(&source), fixed("2")]));
    let mut cards = vec![source.clone(), between.clone()];
    cards.extend(
        with_the_figure_everywhere(&used(&between))
            .into_iter()
            .map(card),
    );
    let removed = json!({ "card": Uuid::now_v7() });
    cards.push(card(op("add", &[removed, used(&between)])));

    for group in cards.chunks(10) {
        let mut group = group.to_vec();
        for needed in [&source, &between] {
            if !group.contains(needed) {
                group.push(needed.clone());
            }
        }
        for answer in values_as(&world, &actor, MERCHANT, &group).await {
            assert_eq!(answer.state, CardState::NoPermission);
            assert!(answer.harvests.is_empty());
        }
    }
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn a_hidden_figure_in_a_circle_or_over_the_limit_is_hidden_and_not_unusable() {
    let world = World::new();
    let actor = world.member(&["title:read"]);
    let hidden = card(cash());
    let mut circle = card(fixed("1"));
    circle["formula"] = op("add", &[used(&circle), used(&hidden)]);
    let large = card(function("sum", &vec![used(&hidden); 7]));
    let larger = card(op("add", &[used(&large), used(&large)]));

    let cards = [circle, larger, large, hidden];
    for answer in values_as(&world, &actor, MERCHANT, &cards).await {
        assert_eq!(answer.state, CardState::NoPermission);
    }
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn a_card_that_cannot_be_used_is_unavailable_and_reads_nothing() {
    let world = World::new();
    let mut one = card(cash());
    let two = card(op("add", &[used(&one), cash()]));
    one["formula"] = used(&two);
    let outside = card(used(&two));
    let seven = card(function("sum", &vec![fixed("1"); 7]));
    let fourteen = card(op("add", &[used(&seven), used(&seven)]));
    let removed = card(op("add", &[cash(), json!({ "card": Uuid::now_v7() })]));
    let after_removed = card(used(&removed));

    let not_usable = CardState::Unavailable(Unavailable::CardNotUsable);
    let gone = CardState::Unavailable(Unavailable::CardRemoved);
    let cards = [outside, one, two, fourteen, removed, after_removed, seven];
    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    let states: Vec<&CardState> = answers.iter().map(|answer| &answer.state).collect();
    assert_eq!(states[..4], [&not_usable; 4]);
    assert_eq!(states[4..6], [&gone; 2]);
    assert!(matches!(states[6], CardState::Ok { .. }));
    assert!(world.sources.calls().is_empty());
}

#[tokio::test]
async fn a_card_with_a_line_per_harvest_cannot_be_used_and_still_answers() {
    let world = World::new();
    let lines = card(world.stock(world.corn, json!({})));
    let cards = [card(used(&lines)), lines];

    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    assert_eq!(
        answers[0].state,
        CardState::Unavailable(Unavailable::CardNotUsable)
    );
    assert!(answers[0].harvests.is_empty());
    assert!(matches!(
        &answers[1].state,
        CardState::Ok {
            shown: Shown::Lines(_),
            ..
        }
    ));
}

#[tokio::test]
async fn a_used_card_keeps_its_filters_and_its_harvest_is_listed() {
    let world = World::new();
    let first = card(world.stock(world.corn, json!({ "season": "first" })));
    let own = world.stock(world.soy, json!({ "harvest": world.soy_harvest }));
    let both = card(op("add", &[used(&first), own.clone()]));
    let plain = op("add", &[first["formula"].clone(), own]);

    let cards = [both, card(plain), first];
    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    assert!(matches!(answers[0].state, CardState::Ok { .. }));
    assert_eq!(answers[0].state, answers[1].state);
    assert_eq!(answers[0].harvests, answers[1].harvests);
    assert_eq!(answers[0].harvests[0].id, world.corn_first);
}

#[tokio::test]
async fn a_card_used_by_many_is_read_once() {
    let world = World::new();
    let source = card(cash());
    let twice = card(op("add", &[used(&source), used(&source)]));
    let again = card(op("add", &[used(&twice), used(&source)]));

    let cards = [again, twice, source];
    let answers = values_as(&world, &world.owner(), MERCHANT, &cards).await;

    let values: Vec<&CardState> = answers.iter().map(|answer| &answer.state).collect();
    for (state, expected) in values.into_iter().zip(["3000.00", "2000.00", "1000.00"]) {
        assert!(
            matches!(state, CardState::Ok { shown: Shown::Value(value), .. } if value == expected)
        );
    }
    assert_eq!(count(&world.sources.calls(), "account_balance"), 1);
}
