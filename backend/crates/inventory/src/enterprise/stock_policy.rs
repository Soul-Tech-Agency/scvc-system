use shared_kernel::value_objects::{MovementKind, TransferPurpose};

use crate::enterprise::entities::movement::{Movement, MovementLine};
use crate::enterprise::value_objects::movement::origin::OriginKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegativePolicy {
    Never,
    OnConfirmation,
    Always,
}

/// A partner's balance of any product may go below zero; the company's own
/// stock (no owner) never does.
pub fn balance_may_go_negative(owner_id: Option<uuid::Uuid>) -> bool {
    owner_id.is_some()
}

fn is_origin(movement: &Movement, line: &MovementLine) -> bool {
    movement
        .lines()
        .first()
        .is_some_and(|first| std::ptr::eq(first, line))
}

fn within_company(movement: &Movement) -> bool {
    movement
        .lines()
        .iter()
        .all(|line| line.company_id() == movement.company_id())
}

/// ADR 0031 D1: how a decreasing line may take its balance below zero.
pub fn negative_policy(movement: &Movement, line: &MovementLine) -> NegativePolicy {
    if line.quantity() >= 0 || !balance_may_go_negative(line.owner_id()) {
        return NegativePolicy::Never;
    }
    let origin = movement.origin().kind();
    match movement.kind() {
        MovementKind::Exit => match origin {
            OriginKind::Ticket => NegativePolicy::Always,
            OriginKind::Manual => NegativePolicy::OnConfirmation,
            _ => NegativePolicy::Never,
        },
        MovementKind::Transfer if is_origin(movement, line) => {
            match (movement.transfer_purpose(), origin) {
                (Some(TransferPurpose::Purchase), _) => NegativePolicy::Always,
                (Some(TransferPurpose::Correction), OriginKind::Manual)
                    if within_company(movement) =>
                {
                    NegativePolicy::OnConfirmation
                }
                _ => NegativePolicy::Never,
            }
        }
        MovementKind::Adjustment if origin == OriginKind::Manual => NegativePolicy::OnConfirmation,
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
    use crate::enterprise::entities::movement::MovementDraft;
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
        negative_policy(movement, &movement.lines()[0])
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
        assert_eq!(
            negative_policy(&purchase, &purchase.lines()[1]),
            NegativePolicy::Never
        );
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
