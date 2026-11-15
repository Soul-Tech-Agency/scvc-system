use shared_kernel::value_objects::{MovementKind, TransferPurpose};

use crate::enterprise::entities::movement::{Movement, MovementLine};
use crate::enterprise::value_objects::movement::origin::OriginKind;

pub fn flow_may_go_negative(
    kind: MovementKind,
    origin: OriginKind,
    transfer_purpose: Option<TransferPurpose>,
) -> bool {
    match kind {
        MovementKind::Exit => matches!(origin, OriginKind::Ticket | OriginKind::Manual),
        MovementKind::Transfer => transfer_purpose == Some(TransferPurpose::Purchase),
        MovementKind::Entry
        | MovementKind::Adjustment
        | MovementKind::Loss
        | MovementKind::Reversal => false,
    }
}

/// A partner's balance of any product may go below zero; the company's own
/// stock (no owner) never does.
pub fn balance_may_go_negative(owner_id: Option<uuid::Uuid>) -> bool {
    owner_id.is_some()
}

pub fn may_go_negative(movement: &Movement, line: &MovementLine) -> bool {
    line.quantity() < 0
        && balance_may_go_negative(line.owner_id())
        && flow_may_go_negative(
            movement.kind(),
            movement.origin().kind(),
            movement.transfer_purpose(),
        )
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::enterprise::entities::movement::MovementDraft;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;

    fn line(owner_id: Option<Uuid>, quantity: i64) -> MovementLine {
        MovementLine::new(
            Uuid::now_v7(),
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
        let first = line(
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
                first.company_id(),
                first.product_id(),
                destination_owner,
                None,
                1_000,
                LineCost::Known(0),
            ));
        }
        Movement::new(MovementDraft {
            company_id: first.company_id(),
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

    fn first_may_go_negative(movement: &Movement) -> bool {
        may_go_negative(movement, &movement.lines()[0])
    }

    #[test]
    fn a_partners_product_of_any_kind_may_go_negative_on_a_ticket_exit_a_manual_exit_and_a_purchase()
     {
        let joao = Some(Uuid::now_v7());

        assert!(first_may_go_negative(&movement(
            MovementKind::Exit,
            MovementOrigin::Ticket(Uuid::now_v7()),
            None,
            joao
        )));
        assert!(first_may_go_negative(&movement(
            MovementKind::Exit,
            MovementOrigin::Manual,
            None,
            joao
        )));
        assert!(first_may_go_negative(&movement(
            MovementKind::Transfer,
            MovementOrigin::Purchase(Uuid::now_v7()),
            Some(TransferPurpose::Purchase),
            joao
        )));
    }

    #[test]
    fn the_company_stock_never_goes_negative() {
        let ticket = MovementOrigin::Ticket(Uuid::now_v7());

        assert!(!first_may_go_negative(&movement(
            MovementKind::Exit,
            ticket,
            None,
            None
        )));
    }

    #[test]
    fn a_loss_an_adjustment_a_correction_a_sale_or_a_destination_line_never_go_negative() {
        let joao = Some(Uuid::now_v7());

        assert!(!first_may_go_negative(&movement(
            MovementKind::Loss,
            MovementOrigin::Manual,
            None,
            joao
        )));
        assert!(!first_may_go_negative(&movement(
            MovementKind::Adjustment,
            MovementOrigin::Manual,
            None,
            joao
        )));
        assert!(!first_may_go_negative(&movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            Some(TransferPurpose::Correction),
            joao
        )));
        assert!(!first_may_go_negative(&movement(
            MovementKind::Transfer,
            MovementOrigin::Manual,
            Some(TransferPurpose::Sale),
            None
        )));
        assert!(!flow_may_go_negative(
            MovementKind::Transfer,
            OriginKind::Manual,
            Some(TransferPurpose::Sale)
        ));
        let purchase = movement(
            MovementKind::Transfer,
            MovementOrigin::Purchase(Uuid::now_v7()),
            Some(TransferPurpose::Purchase),
            joao,
        );
        assert!(!may_go_negative(&purchase, &purchase.lines()[1]));
    }

    #[test]
    fn no_reversal_goes_negative() {
        assert!(!flow_may_go_negative(
            MovementKind::Reversal,
            OriginKind::Reversal,
            None
        ));
        assert!(!flow_may_go_negative(
            MovementKind::Exit,
            OriginKind::FieldApplication,
            None
        ));
    }
}
