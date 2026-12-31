use shared_kernel::value_objects::{CompanyKind, MovementKind, TicketStockKind, TransferPurpose};

use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::OriginKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativePolicy {
    Never,
    OnConfirmation,
    Always,
    /// Below zero only to exactly this balance, which a person read and accepted.
    Accepted(i64),
}

/// EST-10 (user, 2026-12-30): the company's own stock may go below zero. This release only reads
/// such a balance; the next one turns this on, so going back one release always finds a version
/// that reads what was written.
pub const COMPANY_NEGATIVE_ACTIVE: bool = false;

fn company_negative_active() -> bool {
    #[cfg(test)]
    if company_negative::switched_on() {
        return true;
    }
    COMPANY_NEGATIVE_ACTIVE
}

/// Whether a ticket may take this owner's grain below zero.
pub fn grain_ticket_may_go_negative(owner_id: Option<uuid::Uuid>) -> bool {
    owner_id.is_some() || company_negative_active()
}

/// The kind of company that refuses this load of a ticket with `application_required`: a farm's own
/// agrochemical or fertilizer leaving without a buyer goes to the field, which `farming` records.
pub fn application_required_in(
    kind: TicketStockKind,
    category: &str,
    owner_id: Option<uuid::Uuid>,
    counterparty_id: Option<uuid::Uuid>,
) -> Option<CompanyKind> {
    (kind == TicketStockKind::Exit
        && owner_id.is_none()
        && counterparty_id.is_none()
        && matches!(category, "agrochemical" | "fertilizer"))
    .then_some(CompanyKind::Farm)
}

fn within_company(movement: &Movement) -> bool {
    movement
        .lines()
        .iter()
        .all(|line| line.company_id() == movement.company_id())
}

/// ADR 0031 D1: how a decreasing line may take its balance below zero. EST-10: the company's own
/// stock follows the same table for `grain`, and also goes below zero on a loss, a sale by transfer
/// and the undoing of a purchase, which a partner's never does; its other products never go below
/// zero, except the residue of a ticket being undone (ADR 0046 D7.4), which needs no switch: only
/// `weighing`, once its own is on, makes such an entry exist.
pub fn negative_policy(movement: &Movement, number: usize, grain: bool) -> NegativePolicy {
    let Some(line) = movement.lines().get(number) else {
        return NegativePolicy::Never;
    };
    if line.quantity() >= 0 || movement.within_balance() {
        return NegativePolicy::Never;
    }
    let reversed = (movement.kind() == MovementKind::Reversal)
        .then(|| movement.reversed_origin())
        .flatten();
    if reversed == Some(OriginKind::TicketResidue) {
        return NegativePolicy::Always;
    }
    let own = line.owner_id().is_none();
    if own && !(grain && company_negative_active()) {
        return NegativePolicy::Never;
    }
    // EST-12: undoing a ticket's entry takes the grain out of `place`. The balances a harvest
    // correction took it through get it back and give it again, so they end as they were.
    if let Some((place, accepted)) = movement.undone_from() {
        return match accepted {
            _ if line.balance_key() != place => NegativePolicy::Always,
            Some(left) => NegativePolicy::Accepted(left),
            None => NegativePolicy::Never,
        };
    }
    let origin = movement.origin().kind();
    match movement.kind() {
        MovementKind::Exit => match origin {
            OriginKind::Ticket => NegativePolicy::Always,
            OriginKind::Manual => NegativePolicy::OnConfirmation,
            _ => NegativePolicy::Never,
        },
        MovementKind::Transfer if number == 0 => match (movement.transfer_purpose(), origin) {
            (
                Some(TransferPurpose::Sale | TransferPurpose::DebtWaived),
                OriginKind::GrainDebtAction,
            ) => NegativePolicy::Always,
            (_, OriginKind::GrainDebtAction) => NegativePolicy::Never,
            (Some(TransferPurpose::Purchase), _) => NegativePolicy::Always,
            (Some(TransferPurpose::Correction), OriginKind::Manual) if within_company(movement) => {
                NegativePolicy::OnConfirmation
            }
            (Some(TransferPurpose::Sale), OriginKind::Manual) if own => {
                NegativePolicy::OnConfirmation
            }
            _ => NegativePolicy::Never,
        },
        MovementKind::Loss if own && origin == OriginKind::Manual => NegativePolicy::OnConfirmation,
        MovementKind::Adjustment if origin == OriginKind::Manual => NegativePolicy::OnConfirmation,
        // ADR 0032 D4: the reversal of a manual movement (an increase
        // adjustment's takes stock) follows the manual rule, and so does the company's
        // side of a purchase; every other reversal never goes below zero (a ticket's
        // entry only when a person accepted it, above).
        MovementKind::Reversal if reversed == Some(OriginKind::GrainDebtAction) => {
            NegativePolicy::Always
        }
        MovementKind::Reversal if movement.reverses_manual() => NegativePolicy::OnConfirmation,
        MovementKind::Reversal if own && reversed == Some(OriginKind::Purchase) => {
            NegativePolicy::OnConfirmation
        }
        MovementKind::Transfer
        | MovementKind::Adjustment
        | MovementKind::Entry
        | MovementKind::Loss
        | MovementKind::Reversal => NegativePolicy::Never,
    }
}

#[cfg(test)]
pub mod company_negative {
    use std::cell::Cell;

    thread_local! {
        static ON: Cell<bool> = const { Cell::new(false) };
    }

    pub fn switched_on() -> bool {
        ON.get()
    }

    /// The next release's rule, on this test's thread, until it is dropped.
    #[must_use]
    pub struct SwitchedOn;

    pub fn switch_on() -> SwitchedOn {
        ON.set(true);
        SwitchedOn
    }

    impl Drop for SwitchedOn {
        fn drop(&mut self) {
            ON.set(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    fn line(company_id: Uuid, owner_id: Option<Uuid>, quantity: i64) -> MovementLine {
        MovementLine::new(
            company_id,
            Uuid::now_v7(),
            owner_id,
            None,
            quantity,
            LineCost::Known(0),
        )
    }

    fn movement(
        kind: MovementKind,
        origin: MovementOrigin,
        transfer_purpose: Option<TransferPurpose>,
        owner_id: Option<Uuid>,
    ) -> Movement {
        let company_id = Uuid::now_v7();
        let first = line(
            company_id,
            owner_id,
            if kind == MovementKind::Entry {
                1_000
            } else {
                -1_000
            },
        );
        let mut lines = vec![first.clone()];
        if kind == MovementKind::Transfer {
            let destination_owner = if transfer_purpose == Some(TransferPurpose::Purchase) {
                None
            } else {
                Some(Uuid::now_v7())
            };
            lines.push(MovementLine::new(
                company_id,
                first.product_id(),
                destination_owner,
                None,
                1_000,
                LineCost::Known(0),
            ));
        }
        Movement::new(MovementDraft {
            company_id,
            kind,
            origin,
            transfer_purpose,
            reason: matches!(kind, MovementKind::Adjustment | MovementKind::Loss)
                .then(|| "Contagem".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        })
        .unwrap()
    }

    fn first(movement: &Movement) -> NegativePolicy {
        negative_policy(movement, 0, true)
    }

    #[test]
    fn a_ticket_exit_and_a_purchase_take_a_partner_below_zero_always() {
        let joao = Some(Uuid::now_v7());

        assert_eq!(
            first(&movement(
                MovementKind::Exit,
                MovementOrigin::Ticket(Uuid::now_v7()),
                None,
                joao
            )),
            NegativePolicy::Always
        );
        assert_eq!(
            first(&movement(
                MovementKind::Transfer,
                MovementOrigin::Purchase(Uuid::now_v7()),
                Some(TransferPurpose::Purchase),
                joao
            )),
            NegativePolicy::Always
        );
    }

    #[test]
    fn a_manual_exit_a_correction_and_a_decrease_adjustment_of_a_partner_need_the_confirmation() {
        let joao = Some(Uuid::now_v7());

        for (kind, purpose) in [
            (MovementKind::Exit, None),
            (MovementKind::Transfer, Some(TransferPurpose::Correction)),
            (MovementKind::Adjustment, None),
        ] {
            assert_eq!(
                first(&movement(kind, MovementOrigin::Manual, purpose, joao)),
                NegativePolicy::OnConfirmation
            );
        }
    }

    #[test]
    fn the_company_stock_never_goes_negative() {
        for (kind, origin, purpose) in [
            (
                MovementKind::Exit,
                MovementOrigin::Ticket(Uuid::now_v7()),
                None,
            ),
            (MovementKind::Exit, MovementOrigin::Manual, None),
            (
                MovementKind::Transfer,
                MovementOrigin::Manual,
                Some(TransferPurpose::Correction),
            ),
            (MovementKind::Adjustment, MovementOrigin::Manual, None),
        ] {
            assert_eq!(
                first(&movement(kind, origin, purpose, None)),
                NegativePolicy::Never
            );
        }
    }

    #[test]
    fn switched_on_the_company_grain_goes_below_zero_and_its_other_products_never_do() {
        let _next_release = company_negative::switch_on();
        let correction = Some(TransferPurpose::Correction);

        for (kind, origin, purpose, expected) in [
            (
                MovementKind::Exit,
                MovementOrigin::Ticket(Uuid::now_v7()),
                None,
                NegativePolicy::Always,
            ),
            (
                MovementKind::Exit,
                MovementOrigin::Manual,
                None,
                NegativePolicy::OnConfirmation,
            ),
            (
                MovementKind::Transfer,
                MovementOrigin::Manual,
                correction,
                NegativePolicy::OnConfirmation,
            ),
            (
                MovementKind::Adjustment,
                MovementOrigin::Manual,
                None,
                NegativePolicy::OnConfirmation,
            ),
            (
                MovementKind::Loss,
                MovementOrigin::Manual,
                None,
                NegativePolicy::OnConfirmation,
            ),
            (
                MovementKind::Transfer,
                MovementOrigin::Manual,
                Some(TransferPurpose::Sale),
                NegativePolicy::OnConfirmation,
            ),
            (
                MovementKind::Exit,
                MovementOrigin::FieldApplication(Uuid::now_v7()),
                None,
                NegativePolicy::Never,
            ),
        ] {
            let own = movement(kind, origin, purpose, None);

            assert_eq!(negative_policy(&own, 0, true), expected, "{kind:?}");
            assert_eq!(negative_policy(&own, 0, false), NegativePolicy::Never);
        }
    }

    #[test]
    fn switched_on_a_partners_loss_still_never_goes_negative() {
        let _next_release = company_negative::switch_on();
        let loss = movement(
            MovementKind::Loss,
            MovementOrigin::Manual,
            None,
            Some(Uuid::now_v7()),
        );

        assert_eq!(first(&loss), NegativePolicy::Never);
    }

    #[test]
    fn the_part_of_a_split_that_fits_never_takes_the_company_below_zero() {
        let _next_release = company_negative::switch_on();
        let own = movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            None,
        )
        .keeping_within_balance(true);

        assert_eq!(negative_policy(&own, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn a_loss_a_sale_a_destination_line_an_increase_or_a_reversal_never_go_negative() {
        let joao = Some(Uuid::now_v7());

        assert_eq!(
            first(&movement(
                MovementKind::Loss,
                MovementOrigin::Manual,
                None,
                joao
            )),
            NegativePolicy::Never
        );
        assert_eq!(
            first(&movement(
                MovementKind::Transfer,
                MovementOrigin::Manual,
                Some(TransferPurpose::Sale),
                None
            )),
            NegativePolicy::Never
        );
        assert_eq!(
            first(&movement(
                MovementKind::Entry,
                MovementOrigin::Manual,
                None,
                joao
            )),
            NegativePolicy::Never
        );
        let purchase = movement(
            MovementKind::Transfer,
            MovementOrigin::Purchase(Uuid::now_v7()),
            Some(TransferPurpose::Purchase),
            joao,
        );
        assert_eq!(negative_policy(&purchase, 1, true), NegativePolicy::Never);
        assert_eq!(
            first(&movement(
                MovementKind::Exit,
                MovementOrigin::FieldApplication(Uuid::now_v7()),
                None,
                joao
            )),
            NegativePolicy::Never
        );
    }
}

#[cfg(test)]
mod reversal_tests {
    use chrono::Utc;
    use shared_kernel::value_objects::{MovementKind, TransferPurpose};
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    fn increase(owner_id: Option<Uuid>) -> Movement {
        let company_id = Uuid::now_v7();
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Adjustment,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: Some("Contagem".to_string()),
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                company_id,
                Uuid::now_v7(),
                owner_id,
                Some(Uuid::now_v7()),
                71_226_040,
                LineCost::Known(0),
            )],
        })
        .unwrap()
    }

    #[test]
    fn the_reversal_of_a_manual_increase_of_a_partner_needs_the_confirmation() {
        let reversal = Movement::reversal(&increase(Some(Uuid::now_v7())), Utc::now()).unwrap();

        assert_eq!(
            negative_policy(&reversal, 0, true),
            NegativePolicy::OnConfirmation
        );
    }

    #[test]
    fn the_reversal_of_a_manual_increase_of_the_company_stock_never_goes_negative() {
        let reversal = Movement::reversal(&increase(None), Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn switched_on_the_reversal_of_a_manual_increase_of_the_company_grain_needs_the_confirmation() {
        let _next_release = company_negative::switch_on();
        let reversal = Movement::reversal(&increase(None), Utc::now()).unwrap();

        assert_eq!(
            negative_policy(&reversal, 0, true),
            NegativePolicy::OnConfirmation
        );
        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Never);
    }

    #[test]
    fn the_reversal_of_a_purchase_takes_only_the_company_grain_below_zero_once_switched_on() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let line = |owner_id, quantity| {
            MovementLine::new(
                company_id,
                product_id,
                owner_id,
                None,
                quantity,
                LineCost::Known(0),
            )
        };
        let purchase = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Purchase(Uuid::now_v7()),
            transfer_purpose: Some(TransferPurpose::Purchase),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![line(Some(Uuid::now_v7()), -10), line(None, 10)],
        })
        .unwrap();
        let reversal = Movement::reversal(&purchase, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 1, true), NegativePolicy::Never);
        let _next_release = company_negative::switch_on();
        assert_eq!(
            negative_policy(&reversal, 1, true),
            NegativePolicy::OnConfirmation
        );
        assert_eq!(negative_policy(&reversal, 1, false), NegativePolicy::Never);
        assert_eq!(negative_policy(&reversal, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn the_reversal_of_a_sale_keeps_never() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let sale = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: Some(TransferPurpose::Sale),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(company_id, product_id, None, None, -10, LineCost::Known(0)),
                MovementLine::new(
                    company_id,
                    product_id,
                    Some(Uuid::now_v7()),
                    None,
                    10,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap();
        let reversal = Movement::reversal(&sale, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 1, true), NegativePolicy::Never);
    }

    fn grain_debt_transfer(purpose: TransferPurpose, from_owner: Option<Uuid>) -> Movement {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let partner = Some(Uuid::now_v7());
        let (from_harvest, to_harvest) = match purpose {
            TransferPurpose::Correction => (Some(Uuid::now_v7()), Some(Uuid::now_v7())),
            _ => (None, None),
        };
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::GrainDebtAction(Uuid::now_v7()),
            transfer_purpose: Some(purpose),
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(
                    company_id,
                    product_id,
                    from_owner,
                    from_harvest,
                    -10,
                    LineCost::Known(0),
                ),
                MovementLine::new(
                    company_id,
                    product_id,
                    from_owner.or(partner),
                    to_harvest,
                    10,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap()
    }

    #[test]
    fn the_origin_line_of_a_grain_debt_action_never_goes_negative() {
        for movement in [
            grain_debt_transfer(TransferPurpose::Sale, None),
            grain_debt_transfer(TransferPurpose::DebtWaived, None),
            grain_debt_transfer(TransferPurpose::Correction, Some(Uuid::now_v7())),
        ] {
            assert_eq!(negative_policy(&movement, 0, true), NegativePolicy::Never);
            assert_eq!(negative_policy(&movement, 1, true), NegativePolicy::Never);
        }
    }

    #[test]
    fn switched_on_a_charge_or_a_waiver_takes_the_company_grain_below_zero() {
        let _next_release = company_negative::switch_on();
        let charge = grain_debt_transfer(TransferPurpose::Sale, None);
        let offset = grain_debt_transfer(TransferPurpose::Correction, Some(Uuid::now_v7()));

        let waiver = grain_debt_transfer(TransferPurpose::DebtWaived, None);
        assert_eq!(negative_policy(&charge, 0, true), NegativePolicy::Always);
        assert_eq!(negative_policy(&waiver, 0, true), NegativePolicy::Always);
        assert_eq!(negative_policy(&charge, 0, false), NegativePolicy::Never);
        assert_eq!(negative_policy(&offset, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn the_reversal_of_a_grain_debt_action_recreates_the_partner_debt_always() {
        for movement in [
            grain_debt_transfer(TransferPurpose::Sale, None),
            grain_debt_transfer(TransferPurpose::DebtWaived, None),
            grain_debt_transfer(TransferPurpose::Correction, Some(Uuid::now_v7())),
        ] {
            let reversal = Movement::reversal(&movement, Utc::now()).unwrap();

            assert_eq!(negative_policy(&reversal, 0, true), NegativePolicy::Never);
            assert_eq!(negative_policy(&reversal, 1, true), NegativePolicy::Always);
        }
    }

    fn entry(origin: MovementOrigin) -> Movement {
        let company_id = Uuid::now_v7();
        Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Entry,
            origin,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                company_id,
                Uuid::now_v7(),
                None,
                None,
                10,
                LineCost::Known(0),
            )],
        })
        .unwrap()
    }

    #[test]
    fn the_reversal_of_a_ticket_residue_entry_takes_the_company_stock_below_zero() {
        let residue = entry(MovementOrigin::TicketResidue(Uuid::now_v7()));
        let reversal = Movement::reversal(&residue, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Always);
        let _next_release = company_negative::switch_on();
        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Always);
    }

    #[test]
    fn the_reversal_of_a_ticket_entry_of_the_company_stock_keeps_never() {
        let ticket = entry(MovementOrigin::Ticket(Uuid::now_v7()));
        let reversal = Movement::reversal(&ticket, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, true), NegativePolicy::Never);
    }

    fn undone_ticket(owner_id: Option<Uuid>, accepted: Option<i64>) -> Movement {
        let company_id = Uuid::now_v7();
        let ticket = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Entry,
            origin: MovementOrigin::Ticket(Uuid::now_v7()),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![MovementLine::new(
                company_id,
                Uuid::now_v7(),
                owner_id,
                None,
                500,
                LineCost::Known(0),
            )],
        })
        .unwrap();
        Movement::reversal(&ticket, Utc::now())
            .unwrap()
            .undoing_from(ticket.first_line().balance_key(), accepted)
    }

    #[test]
    fn a_partners_ticket_entry_goes_below_zero_only_to_the_balance_a_person_accepted() {
        let joao = Some(Uuid::now_v7());

        assert_eq!(
            negative_policy(&undone_ticket(joao, Some(-450)), 0, true),
            NegativePolicy::Accepted(-450)
        );
        assert_eq!(
            negative_policy(&undone_ticket(joao, None), 0, true),
            NegativePolicy::Never
        );
    }

    #[test]
    fn accepting_takes_the_company_grain_below_zero_only_once_switched_on() {
        let own = undone_ticket(None, Some(-450));

        assert_eq!(negative_policy(&own, 0, true), NegativePolicy::Never);
        let _next_release = company_negative::switch_on();
        assert_eq!(
            negative_policy(&own, 0, true),
            NegativePolicy::Accepted(-450)
        );
        assert_eq!(negative_policy(&own, 0, false), NegativePolicy::Never);
    }

    #[test]
    fn a_balance_the_grain_only_went_through_never_refuses_the_undo() {
        let elsewhere = (Uuid::now_v7(), Uuid::now_v7(), None, Some(Uuid::now_v7()));
        let undone = undone_ticket(Some(Uuid::now_v7()), None).undoing_from(elsewhere, None);

        assert_eq!(negative_policy(&undone, 0, true), NegativePolicy::Always);
    }
}
