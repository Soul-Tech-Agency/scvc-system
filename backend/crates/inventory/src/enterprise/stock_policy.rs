use shared_kernel::value_objects::{MovementKind, TransferPurpose};

use crate::enterprise::entities::movement::Movement;
use crate::enterprise::value_objects::movement::origin::OriginKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativePolicy {
    Never,
    OnConfirmation,
    Always,
}

/// A partner's balance of any product may go below zero by the partner's
/// rules; the company's own stock (no owner) only as `negative_policy` caps it.
pub fn balance_may_go_negative(owner_id: Option<uuid::Uuid>) -> bool {
    owner_id.is_some()
}

fn within_company(movement: &Movement) -> bool {
    movement
        .lines()
        .iter()
        .all(|line| line.company_id() == movement.company_id())
}

/// ADR 0031 D1 and ADR 0052 D1: how a decreasing line may take its balance
/// below zero. The company's own stock follows the partner's answer only for
/// a `Grain` product, capped at `OnConfirmation`, except a ticket exit a
/// "Cobrir com entrada" closing nets against its adjustment (ADR 0052 A5; the
/// repository checks the closing's adjustment and the first posting).
pub fn negative_policy(movement: &Movement, number: usize, grain: bool) -> NegativePolicy {
    let Some(line) = movement.lines().get(number) else {
        return NegativePolicy::Never;
    };
    if line.quantity() >= 0 {
        return NegativePolicy::Never;
    }
    if reversed_origin(movement) == Some(OriginKind::TicketResidue) && line.owner_id().is_none() {
        return NegativePolicy::Always;
    }
    if nets_a_cover_surplus(movement, grain) && line.owner_id().is_none() {
        return NegativePolicy::Always;
    }
    let policy = partner_policy(movement, number);
    if balance_may_go_negative(line.owner_id()) {
        return policy;
    }
    match policy {
        NegativePolicy::OnConfirmation if grain => NegativePolicy::OnConfirmation,
        NegativePolicy::Never | NegativePolicy::OnConfirmation | NegativePolicy::Always => {
            NegativePolicy::Never
        }
    }
}

fn nets_a_cover_surplus(movement: &Movement, grain: bool) -> bool {
    grain
        && movement.netted_surplus().is_some()
        && movement.kind() == MovementKind::Exit
        && movement.origin().kind() == OriginKind::Ticket
}

fn reversed_origin(movement: &Movement) -> Option<OriginKind> {
    (movement.kind() == MovementKind::Reversal)
        .then(|| movement.reversed_origin())
        .flatten()
}

fn partner_policy(movement: &Movement, number: usize) -> NegativePolicy {
    let origin = movement.origin().kind();
    let reversed = reversed_origin(movement);
    match movement.kind() {
        MovementKind::Exit => match origin {
            OriginKind::Ticket => NegativePolicy::Always,
            OriginKind::Manual => NegativePolicy::OnConfirmation,
            _ => NegativePolicy::Never,
        },
        MovementKind::Transfer if number == 0 => match (movement.transfer_purpose(), origin) {
            (_, OriginKind::GrainDebtAction) => NegativePolicy::Never,
            (Some(TransferPurpose::Purchase), _) => NegativePolicy::Always,
            (Some(TransferPurpose::Correction), OriginKind::Manual) if within_company(movement) => {
                NegativePolicy::OnConfirmation
            }
            _ => NegativePolicy::Never,
        },
        MovementKind::Adjustment if origin == OriginKind::Manual => NegativePolicy::OnConfirmation,
        // ADR 0032 D4: the reversal of a manual movement (an increase
        // adjustment's takes stock) follows the manual rule; every other
        // reversal never goes below zero.
        MovementKind::Reversal if reversed == Some(OriginKind::GrainDebtAction) => {
            NegativePolicy::Always
        }
        MovementKind::Reversal if movement.reverses_manual() => NegativePolicy::OnConfirmation,
        MovementKind::Transfer
        | MovementKind::Adjustment
        | MovementKind::Entry
        | MovementKind::Loss
        | MovementKind::Reversal => NegativePolicy::Never,
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::movement::{MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::closing_cover::NettedSurplus;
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
        negative_policy(movement, 0, false)
    }

    fn company(
        kind: MovementKind,
        origin: MovementOrigin,
        purpose: Option<TransferPurpose>,
    ) -> (NegativePolicy, NegativePolicy, NegativePolicy) {
        let partner = movement(kind, origin, purpose, Some(Uuid::now_v7()));
        let own = movement(kind, origin, purpose, None);
        (
            negative_policy(&partner, 0, false),
            negative_policy(&own, 0, true),
            negative_policy(&own, 0, false),
        )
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
    fn the_company_grain_takes_the_manual_confirmation_and_non_grain_never() {
        for (kind, purpose) in [
            (MovementKind::Exit, None),
            (MovementKind::Transfer, Some(TransferPurpose::Correction)),
            (MovementKind::Adjustment, None),
        ] {
            assert_eq!(
                company(kind, MovementOrigin::Manual, purpose),
                (
                    NegativePolicy::OnConfirmation,
                    NegativePolicy::OnConfirmation,
                    NegativePolicy::Never
                )
            );
        }
    }

    #[test]
    fn what_a_partner_always_may_the_company_never_does() {
        assert_eq!(
            company(
                MovementKind::Exit,
                MovementOrigin::Ticket(Uuid::now_v7()),
                None
            ),
            (
                NegativePolicy::Always,
                NegativePolicy::Never,
                NegativePolicy::Never
            )
        );
    }

    #[test]
    fn the_never_flows_stay_never_for_the_company_grain() {
        for (kind, origin) in [
            (MovementKind::Loss, MovementOrigin::Manual),
            (
                MovementKind::Exit,
                MovementOrigin::FieldApplication(Uuid::now_v7()),
            ),
        ] {
            assert_eq!(
                company(kind, origin, None),
                (
                    NegativePolicy::Never,
                    NegativePolicy::Never,
                    NegativePolicy::Never
                )
            );
        }
        let sale = movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            Some(TransferPurpose::Sale),
            None,
        );
        assert_eq!(negative_policy(&sale, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn a_transfer_of_the_company_grain_to_another_company_never_goes_negative() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let correction = Movement::new(MovementDraft {
            company_id,
            kind: MovementKind::Transfer,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines: vec![
                MovementLine::new(company_id, product_id, None, None, -10, LineCost::Known(0)),
                MovementLine::new(
                    Uuid::now_v7(),
                    product_id,
                    None,
                    None,
                    10,
                    LineCost::Known(0),
                ),
            ],
        })
        .unwrap();

        assert_eq!(negative_policy(&correction, 0, true), NegativePolicy::Never);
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

    fn netted(movement: Movement) -> Movement {
        movement.netting_surplus(Some(NettedSurplus::new(Uuid::now_v7())))
    }

    #[test]
    fn a_ticket_exit_a_cover_closing_nets_takes_the_company_grain_below_zero_always() {
        let exit = netted(movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            None,
        ));

        assert_eq!(negative_policy(&exit, 0, true), NegativePolicy::Always);
    }

    #[test]
    fn a_company_ticket_exit_without_the_netting_keeps_never() {
        let exit = movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            None,
        );

        assert_eq!(negative_policy(&exit, 0, true), NegativePolicy::Never);
    }

    #[test]
    fn the_netting_applies_only_to_a_ticket_exit_of_grain() {
        let outside_grain = netted(movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            None,
        ));
        let manual = netted(movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            None,
            None,
        ));
        let loss = netted(movement(
            MovementKind::Loss,
            MovementOrigin::Manual,
            None,
            None,
        ));

        assert_eq!(
            negative_policy(&outside_grain, 0, false),
            NegativePolicy::Never
        );
        assert_eq!(
            negative_policy(&manual, 0, true),
            NegativePolicy::OnConfirmation
        );
        assert_eq!(negative_policy(&loss, 0, true), NegativePolicy::Never);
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
                75_926_040,
                LineCost::Known(0),
            )],
        })
        .unwrap()
    }

    #[test]
    fn the_reversal_of_a_manual_increase_of_a_partner_needs_the_confirmation() {
        let reversal = Movement::reversal(&increase(Some(Uuid::now_v7())), Utc::now()).unwrap();

        assert_eq!(
            negative_policy(&reversal, 0, false),
            NegativePolicy::OnConfirmation
        );
    }

    #[test]
    fn the_reversal_of_a_manual_increase_of_the_company_grain_needs_the_confirmation() {
        let reversal = Movement::reversal(&increase(None), Utc::now()).unwrap();

        assert_eq!(
            negative_policy(&reversal, 0, true),
            NegativePolicy::OnConfirmation
        );
    }

    #[test]
    fn the_reversal_of_a_manual_increase_of_a_company_product_outside_grain_never_goes_negative() {
        let reversal = Movement::reversal(&increase(None), Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Never);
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

        assert_eq!(negative_policy(&reversal, 1, false), NegativePolicy::Never);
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
            assert_eq!(negative_policy(&movement, 0, false), NegativePolicy::Never);
            assert_eq!(negative_policy(&movement, 1, false), NegativePolicy::Never);
        }
    }

    #[test]
    fn the_reversal_of_a_grain_debt_action_recreates_the_partner_debt_always() {
        for movement in [
            grain_debt_transfer(TransferPurpose::Sale, None),
            grain_debt_transfer(TransferPurpose::DebtWaived, None),
            grain_debt_transfer(TransferPurpose::Correction, Some(Uuid::now_v7())),
        ] {
            let reversal = Movement::reversal(&movement, Utc::now()).unwrap();

            assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Never);
            assert_eq!(negative_policy(&reversal, 1, false), NegativePolicy::Always);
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
    fn the_reversal_of_a_ticket_residue_entry_takes_the_company_stock_below_zero_always() {
        let residue = entry(MovementOrigin::TicketResidue(Uuid::now_v7()));
        let reversal = Movement::reversal(&residue, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Always);
    }

    #[test]
    fn the_reversal_of_a_ticket_entry_of_the_company_stock_keeps_never() {
        let ticket = entry(MovementOrigin::Ticket(Uuid::now_v7()));
        let reversal = Movement::reversal(&ticket, Utc::now()).unwrap();

        assert_eq!(negative_policy(&reversal, 0, false), NegativePolicy::Never);
    }
}
