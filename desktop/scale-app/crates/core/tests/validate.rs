mod common;

use common::{brt, ticket};
use rust_decimal::Decimal;
use scale_core::body::validate;
use scale_core::{Direction, Discount, TicketProblem};

fn base() -> scale_core::ScaleTicket {
    ticket(1, brt(2026, 10, 20, 8, 0))
}

#[test]
fn a_complete_ticket_is_valid() {
    assert_eq!(validate(&base()), Ok(()));
}

#[test]
fn second_weighing_before_the_first() {
    let mut t = base();
    t.first_weighing_at = t.second_weighing_at + chrono::Duration::minutes(1);
    assert_eq!(validate(&t), Err(TicketProblem::SecondBeforeFirst));
    t.first_weighing_at = t.second_weighing_at;
    assert_eq!(validate(&t), Ok(()));
}

#[test]
fn discounts_above_the_net_weight() {
    let mut t = base();
    let net = Decimal::from(t.gross_weight_kg - t.tare_weight_kg);
    t.discounts[0].weight_kg = net;
    assert_eq!(validate(&t), Ok(()));
    t.discounts.push(Discount {
        external_id: "2".into(),
        name: Some("Impureza".into()),
        measured_value: None,
        discount_percentage: None,
        weight_kg: Decimal::new(1, 3),
    });
    assert_eq!(validate(&t), Err(TicketProblem::DiscountsExceedNet));
}

#[test]
fn discount_percentage_out_of_range() {
    for (p, ok) in [
        (Decimal::ZERO, true),
        (Decimal::ONE_HUNDRED, true),
        (Decimal::new(-1, 3), false),
        (Decimal::new(100001, 3), false),
    ] {
        let mut t = base();
        t.discounts[0].discount_percentage = Some(p);
        let expected = if ok {
            Ok(())
        } else {
            Err(TicketProblem::DiscountOutOfRange {
                discount_id: "1".into(),
            })
        };
        assert_eq!(validate(&t), expected, "percentage {p}");
    }
}

#[test]
fn negative_discount_weight() {
    let mut t = base();
    t.discounts[0].weight_kg = Decimal::new(-1, 3);
    assert_eq!(
        validate(&t),
        Err(TicketProblem::DiscountOutOfRange {
            discount_id: "1".into()
        })
    );
}

#[test]
fn discount_weight_with_more_than_three_places() {
    let mut t = base();
    t.discounts[0].weight_kg = Decimal::new(85751, 4);
    assert_eq!(
        validate(&t),
        Err(TicketProblem::DiscountTooPrecise {
            discount_id: "1".into()
        })
    );
    t.discounts[0].weight_kg = Decimal::new(8575000, 4);
    assert_eq!(validate(&t), Ok(()), "trailing zeros are not extra places");
}

#[test]
fn discounts_on_an_outbound_ticket() {
    let mut t = base();
    t.direction = Direction::Outbound;
    assert_eq!(validate(&t), Err(TicketProblem::DiscountOnOutbound));
    t.discounts.clear();
    assert_eq!(validate(&t), Ok(()));
}

#[test]
fn weights_out_of_range() {
    let mut t = base();
    t.gross_weight_kg = 0;
    assert_eq!(validate(&t), Err(TicketProblem::WeightOutOfRange));
    let mut t = base();
    t.tare_weight_kg = -20;
    assert_eq!(validate(&t), Err(TicketProblem::WeightOutOfRange));
}

#[test]
fn gross_below_tare_is_a_weight_problem_not_a_discount_one() {
    let mut t = base();
    t.discounts.clear();
    t.gross_weight_kg = 10_000;
    t.tare_weight_kg = 12_000;
    assert_eq!(validate(&t), Err(TicketProblem::WeightOutOfRange));
    let mut t = base();
    t.gross_weight_kg = 10_000;
    t.tare_weight_kg = 12_000;
    assert_eq!(validate(&t), Err(TicketProblem::WeightOutOfRange));
}
