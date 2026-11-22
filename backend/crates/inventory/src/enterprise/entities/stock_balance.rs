use std::collections::{HashMap, HashSet};

use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use uuid::Uuid;

use super::Movement;
use crate::enterprise::value_objects::MeasurementUnit;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct BalanceAddress {
    pub(crate) company_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct BalanceState {
    pub(crate) quantity: i64,
    pub(crate) value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StockBalance {
    pub(crate) company_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) quantity: i64,
    pub(crate) value: i64,
    pub(crate) unit: MeasurementUnit,
    pub(crate) grain: bool,
}

impl StockBalance {
    pub(crate) fn average_cost(&self) -> Option<i64> {
        average_cost(self.value, self.quantity, self.unit, self.grain)
    }
}

fn round_half_up(numerator: i128, denominator: i128) -> i128 {
    (2 * numerator + denominator) / (2 * denominator)
}

pub(crate) fn average_cost(
    value: i64,
    quantity: i64,
    unit: MeasurementUnit,
    grain: bool,
) -> Option<i64> {
    if grain || quantity <= 0 {
        return None;
    }
    let cents = round_half_up(
        i128::from(value) * i128::from(unit.smallest_per_unit()),
        i128::from(quantity),
    );
    i64::try_from(cents).ok()
}

pub(crate) fn decrease_cost(value: i64, quantity: i64, moved: i64) -> i64 {
    if quantity <= 0 {
        return 0;
    }
    let cost = round_half_up(i128::from(value) * i128::from(moved), i128::from(quantity));
    i64::try_from(cost).unwrap_or(value)
}

pub(crate) fn pick_harvest(
    candidates: &[(Uuid, chrono::NaiveDate)],
    quantities: &HashMap<Option<Uuid>, i64>,
    needed: i64,
) -> Option<Option<Uuid>> {
    let mut ordered = candidates.to_vec();
    ordered.sort_by_key(|(id, starts_on)| std::cmp::Reverse((*starts_on, *id)));
    ordered
        .into_iter()
        .map(|(id, _)| Some(id))
        .chain(std::iter::once(None))
        .find(|harvest| quantities.get(harvest).copied().unwrap_or(0) >= needed)
}

pub(crate) fn pick_outbound_harvest(
    candidates: &[(Uuid, chrono::NaiveDate)],
    quantities: &HashMap<Option<Uuid>, i64>,
    needed: i64,
    grain: bool,
) -> Option<Option<Uuid>> {
    pick_harvest(candidates, quantities, needed).or_else(|| {
        grain.then(|| {
            candidates
                .iter()
                .max_by_key(|(id, starts_on)| (*starts_on, *id))
                .map(|(id, _)| *id)
        })
    })
}

pub(crate) fn address(line: &super::MovementLine) -> BalanceAddress {
    BalanceAddress {
        company_id: line.company_id,
        product_id: line.product_id,
        owner_id: line.owner_id,
        harvest_id: line.harvest_id,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PricingError {
    InsufficientStock,
    TooLarge,
}

pub(crate) struct PricedLine {
    pub(crate) address: BalanceAddress,
    pub(crate) quantity: i64,
    pub(crate) cost: i64,
    pub(crate) guarded: bool,
}

pub(crate) fn price_lines(
    movement: &mut Movement,
    balances: &HashMap<BalanceAddress, BalanceState>,
    grain_products: &HashSet<Uuid>,
) -> Result<Vec<PricedLine>, PricingError> {
    let mut states = balances.clone();
    let mut costs = Vec::with_capacity(movement.lines().len());
    let mut priced = Vec::with_capacity(movement.lines().len());
    let reversal = movement.kind() == MovementKind::Reversal;
    let purchase = movement.kind() == MovementKind::Transfer
        && movement.transfer_purpose() == Some(TransferPurpose::Purchase);
    for line in movement.lines() {
        let key = address(line);
        let grain = grain_products.contains(&line.product_id);
        let state = states.entry(key).or_default();
        let guarded = line.quantity < 0 && (!grain || purchase);
        let cost = if line.quantity > 0 {
            let cost = if grain {
                0
            } else if movement.kind() == MovementKind::Transfer && line.line == 2 {
                -costs.first().copied().unwrap_or(0)
            } else {
                line.cost.max(0)
            };
            state.quantity = state
                .quantity
                .checked_add(line.quantity)
                .ok_or(PricingError::TooLarge)?;
            state.value = state
                .value
                .checked_add(cost)
                .ok_or(PricingError::TooLarge)?;
            cost
        } else {
            let moved = -line.quantity;
            if guarded && state.quantity < moved {
                return Err(PricingError::InsufficientStock);
            }
            let cost = if grain {
                0
            } else if reversal {
                -line.cost
            } else {
                decrease_cost(state.value, state.quantity, moved)
            };
            state.quantity = state
                .quantity
                .checked_sub(moved)
                .ok_or(PricingError::TooLarge)?;
            state.value = if state.quantity == 0 {
                0
            } else {
                (state.value - cost).max(0)
            };
            -cost
        };
        costs.push(cost);
        priced.push(PricedLine {
            address: key,
            quantity: line.quantity,
            cost: cost.abs(),
            guarded,
        });
    }
    movement.set_costs(&costs);
    Ok(priced)
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::TransferPurpose;

    use super::*;
    use crate::enterprise::entities::movement::tests::{draft, line};
    use crate::enterprise::entities::{MovementDraft, MovementLine};

    fn priced(
        mut draft: MovementDraft,
        balances: &[(BalanceAddress, BalanceState)],
        grain: &[Uuid],
    ) -> Result<Movement, PricingError> {
        draft.occurred_at = Utc::now() - chrono::Duration::minutes(1);
        let mut movement = Movement::new(draft, Utc::now()).unwrap();
        price_lines(
            &mut movement,
            &balances.iter().copied().collect(),
            &grain.iter().copied().collect(),
        )?;
        Ok(movement)
    }

    fn at(line: &MovementLine) -> BalanceAddress {
        address(line)
    }

    #[test]
    fn an_outbound_ticket_takes_the_latest_harvest_with_enough_then_sem_safra() {
        let older = Uuid::now_v7();
        let newer = Uuid::now_v7();
        let candidates = [
            (older, "2024-09-01".parse().unwrap()),
            (newer, "2025-09-01".parse().unwrap()),
        ];
        let quantities: HashMap<Option<Uuid>, i64> =
            [(Some(older), 100), (Some(newer), 40), (None, 70)].into();

        assert_eq!(
            pick_harvest(&candidates, &quantities, 40),
            Some(Some(newer))
        );
        assert_eq!(
            pick_harvest(&candidates, &quantities, 41),
            Some(Some(older))
        );
        assert_eq!(pick_harvest(&candidates, &quantities, 101), None);
        assert_eq!(pick_harvest(&[], &quantities, 70), Some(None));
        assert_eq!(pick_harvest(&[], &HashMap::new(), 1), None);
    }

    #[test]
    fn an_outbound_grain_ticket_no_harvest_covers_takes_the_latest_harvest_started() {
        let older = Uuid::now_v7();
        let newer = Uuid::now_v7();
        let candidates = [
            (newer, "2025-09-01".parse().unwrap()),
            (older, "2024-09-01".parse().unwrap()),
        ];
        let quantities: HashMap<Option<Uuid>, i64> =
            [(Some(older), 100), (Some(newer), 40), (None, 70)].into();

        assert_eq!(
            pick_outbound_harvest(&candidates, &quantities, 1_000, true),
            Some(Some(newer))
        );
        assert_eq!(
            pick_outbound_harvest(&[], &quantities, 1_000, true),
            Some(None)
        );
        assert_eq!(
            pick_outbound_harvest(&candidates, &quantities, 41, true),
            Some(Some(older))
        );
        assert_eq!(
            pick_outbound_harvest(&candidates, &quantities, 1_000, false),
            None
        );
    }

    #[test]
    fn a_grain_decrease_beyond_the_balance_goes_negative_unguarded() {
        let product_id = Uuid::now_v7();
        let exit = line(Uuid::now_v7(), product_id, -10);
        let key = at(&exit);
        let mut movement =
            Movement::new(draft(MovementKind::Exit, vec![exit]), Utc::now()).unwrap();
        let balances: HashMap<_, _> = [(
            key,
            BalanceState {
                quantity: 4,
                value: 0,
            },
        )]
        .into();

        let priced = price_lines(&mut movement, &balances, &[product_id].into()).unwrap();

        assert_eq!(movement.lines()[0].cost, 0);
        assert_eq!(priced[0].cost, 0);
        assert!(!priced[0].guarded);
        let missing = line(Uuid::now_v7(), product_id, -1);
        assert!(priced_ok(
            draft(MovementKind::Loss, vec![missing]),
            &[product_id]
        ));
    }

    fn priced_ok(mut draft: MovementDraft, grain: &[Uuid]) -> bool {
        draft.reason = Some("quebra".into());
        priced(draft, &[], grain).is_ok()
    }

    #[test]
    fn an_item_decrease_stays_guarded() {
        let exit = line(Uuid::now_v7(), Uuid::now_v7(), -3);
        let key = at(&exit);
        let mut movement =
            Movement::new(draft(MovementKind::Exit, vec![exit]), Utc::now()).unwrap();
        let balances: HashMap<_, _> = [(
            key,
            BalanceState {
                quantity: 3,
                value: 9,
            },
        )]
        .into();

        let priced = price_lines(&mut movement, &balances, &HashSet::new()).unwrap();

        assert!(priced[0].guarded);
    }

    #[test]
    fn a_grain_purchase_transfer_never_takes_the_producer_below_zero() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let producer = Some(Uuid::now_v7());
        let origin = MovementLine::new(1, company_id, product_id, producer, None, -5, 0);
        let destination = MovementLine::new(2, company_id, product_id, None, None, 5, 0);
        let key = at(&origin);
        let mut purchase = draft(MovementKind::Transfer, vec![origin, destination]);
        purchase.transfer_purpose = Some(TransferPurpose::Purchase);
        let mut sale = purchase.clone();
        sale.transfer_purpose = Some(TransferPurpose::Correction);
        let short = [(
            key,
            BalanceState {
                quantity: 4,
                value: 0,
            },
        )];
        let negative = [(
            key,
            BalanceState {
                quantity: -4,
                value: 0,
            },
        )];

        assert_eq!(
            priced(purchase.clone(), &short, &[product_id]).err(),
            Some(PricingError::InsufficientStock)
        );
        assert_eq!(
            priced(purchase, &negative, &[product_id]).err(),
            Some(PricingError::InsufficientStock)
        );
        assert!(priced(sale, &short, &[product_id]).is_ok());
    }

    #[test]
    fn a_grain_reversal_may_go_negative_but_an_item_reversal_may_not() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let entry_line = MovementLine::new(1, company_id, product_id, None, None, 10, 0);
        let entry = Movement::new(
            draft(MovementKind::Entry, vec![entry_line.clone()]),
            Utc::now(),
        )
        .unwrap();
        let balances: HashMap<_, _> = [(
            at(&entry_line),
            BalanceState {
                quantity: 4,
                value: 0,
            },
        )]
        .into();

        let grain = price_lines(
            &mut entry.reversal(Utc::now()),
            &balances,
            &[product_id].into(),
        );
        let item = price_lines(&mut entry.reversal(Utc::now()), &balances, &HashSet::new());

        assert!(grain.is_ok());
        assert_eq!(item.err(), Some(PricingError::InsufficientStock));
    }

    #[test]
    fn decrease_cost_rounds_half_up() {
        assert_eq!(decrease_cost(1_830_000, 3_000_000, 1_200_000), 732_000);
        assert_eq!(decrease_cost(10, 4, 1), 3);
        assert_eq!(decrease_cost(10, 3, 1), 3);
        assert_eq!(decrease_cost(i64::MAX, i64::MAX, i64::MAX), i64::MAX);
    }

    #[test]
    fn average_cost_is_in_cents_per_kg_liter_or_unit() {
        assert_eq!(
            average_cost(1_830_000, 3_000_000, MeasurementUnit::Liter, false),
            Some(610)
        );
        assert_eq!(
            average_cost(1_000, 3, MeasurementUnit::Unit, false),
            Some(333)
        );
        assert_eq!(average_cost(5, 2, MeasurementUnit::Unit, false), Some(3));
        assert_eq!(average_cost(0, 0, MeasurementUnit::Liter, false), None);
        assert_eq!(average_cost(100, 10, MeasurementUnit::Kilogram, true), None);
    }

    #[test]
    fn the_diesel_example_of_the_doc() {
        let company_id = Uuid::now_v7();
        let diesel = Uuid::now_v7();
        let exit = line(company_id, diesel, -1_200_000);
        let key = at(&exit);
        let movement = priced(
            draft(MovementKind::Exit, vec![exit]),
            &[(
                key,
                BalanceState {
                    quantity: 3_000_000,
                    value: 1_830_000,
                },
            )],
            &[],
        )
        .unwrap();

        assert_eq!(movement.lines()[0].cost, -732_000);
    }

    #[test]
    fn a_decrease_without_enough_stock_is_insufficient() {
        let exit = line(Uuid::now_v7(), Uuid::now_v7(), -5);
        let key = at(&exit);

        let result = priced(
            draft(MovementKind::Exit, vec![exit]),
            &[(
                key,
                BalanceState {
                    quantity: 4,
                    value: 40,
                },
            )],
            &[],
        );

        assert_eq!(result.err(), Some(PricingError::InsufficientStock));
        let missing = line(Uuid::now_v7(), Uuid::now_v7(), -1);
        assert!(priced(draft(MovementKind::Exit, vec![missing]), &[], &[]).is_err());
    }

    #[test]
    fn a_transfer_destination_takes_the_origin_cost() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let origin = MovementLine::new(1, company_id, product_id, None, None, -1, 0);
        let destination =
            MovementLine::new(2, company_id, product_id, Some(Uuid::now_v7()), None, 1, 0);
        let key = at(&origin);
        let mut transfer = draft(MovementKind::Transfer, vec![origin, destination]);
        transfer.transfer_purpose = Some(TransferPurpose::Sale);

        let movement = priced(
            transfer,
            &[(
                key,
                BalanceState {
                    quantity: 3,
                    value: 10,
                },
            )],
            &[],
        )
        .unwrap();

        assert_eq!(movement.lines()[0].cost, -3);
        assert_eq!(movement.lines()[1].cost, 3);
    }

    #[test]
    fn grain_is_never_valued() {
        let product_id = Uuid::now_v7();
        let mut entry = line(Uuid::now_v7(), product_id, 1000);
        entry.cost = 500;

        let movement = priced(draft(MovementKind::Entry, vec![entry]), &[], &[product_id]).unwrap();

        assert_eq!(movement.lines()[0].cost, 0);
    }

    #[test]
    fn the_last_unit_out_takes_the_whole_value() {
        let exit = line(Uuid::now_v7(), Uuid::now_v7(), -3);
        let key = at(&exit);

        let movement = priced(
            draft(MovementKind::Exit, vec![exit]),
            &[(
                key,
                BalanceState {
                    quantity: 3,
                    value: 10,
                },
            )],
            &[],
        )
        .unwrap();

        assert_eq!(movement.lines()[0].cost, -10);
    }

    #[test]
    fn a_reversal_uses_the_reversed_costs_and_never_leaves_a_negative_value() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let entry_line = MovementLine::new(1, company_id, product_id, None, None, 10, 1_000);
        let mut entry = Movement::new(
            draft(MovementKind::Entry, vec![entry_line.clone()]),
            Utc::now(),
        )
        .unwrap();
        entry.set_costs(&[1_000]);
        let mut reversal = entry.reversal(Utc::now());
        let balances: HashMap<_, _> = [(
            at(&entry_line),
            BalanceState {
                quantity: 20,
                value: 600,
            },
        )]
        .into();

        let priced = price_lines(&mut reversal, &balances, &HashSet::new()).unwrap();

        assert_eq!(reversal.lines()[0].cost, -1_000);
        assert_eq!(priced[0].cost, 1_000);
    }
}
