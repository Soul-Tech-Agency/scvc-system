use chrono::{DateTime, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::{MovementKind, TransferPurpose};
use uuid::Uuid;

use super::micros;
use crate::enterprise::value_objects::MovementOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MovementLine {
    pub(crate) line: i16,
    pub(crate) company_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) owner_id: Option<Uuid>,
    pub(crate) harvest_id: Option<Uuid>,
    pub(crate) quantity: i64,
    pub(crate) cost: i64,
}

impl MovementLine {
    pub(crate) fn new(
        line: i16,
        company_id: Uuid,
        product_id: Uuid,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
        cost: i64,
    ) -> Self {
        Self {
            line,
            company_id,
            product_id,
            owner_id,
            harvest_id,
            quantity,
            cost,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MovementDraft {
    pub(crate) company_id: Uuid,
    pub(crate) kind: MovementKind,
    pub(crate) origin: MovementOrigin,
    pub(crate) transfer_purpose: Option<TransferPurpose>,
    pub(crate) reason: Option<String>,
    pub(crate) counterparty_id: Option<Uuid>,
    pub(crate) used_in_harvest_id: Option<Uuid>,
    pub(crate) occurred_at: DateTime<Utc>,
    pub(crate) grain: bool,
    pub(crate) lines: Vec<MovementLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Movement {
    id: Uuid,
    company_id: Uuid,
    kind: MovementKind,
    origin: MovementOrigin,
    transfer_purpose: Option<TransferPurpose>,
    reason: Option<String>,
    counterparty_id: Option<Uuid>,
    used_in_harvest_id: Option<Uuid>,
    occurred_at: DateTime<Utc>,
    created_at: DateTime<Utc>,
    lines: Vec<MovementLine>,
    reversed_by: Option<Uuid>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::invalid(field, message)
}

fn check_origin(
    kind: MovementKind,
    origin: MovementOrigin,
    purpose: Option<TransferPurpose>,
) -> Result<(), DomainError> {
    let valid = match origin {
        MovementOrigin::Manual => kind != MovementKind::Reversal,
        MovementOrigin::Ticket(_) => matches!(kind, MovementKind::Entry | MovementKind::Exit),
        MovementOrigin::Purchase(_) => {
            kind == MovementKind::Transfer && purpose == Some(TransferPurpose::Purchase)
        }
        MovementOrigin::InputPurchase(_) => kind == MovementKind::Entry,
        MovementOrigin::Reversal(_) => kind == MovementKind::Reversal,
    };
    if valid {
        Ok(())
    } else {
        Err(invalid(
            "origin",
            "Origem incompatível com o tipo do movimento.",
        ))
    }
}

fn check_lines(kind: MovementKind, lines: &[MovementLine]) -> Result<(), DomainError> {
    if lines.iter().any(|l| l.quantity == 0) {
        return Err(invalid("quantity", "A quantidade não pode ser zero."));
    }
    let numbered = lines
        .iter()
        .enumerate()
        .all(|(index, l)| i64::from(l.line) == index as i64 + 1);
    let shape = match (kind, lines) {
        (MovementKind::Entry, [line]) => line.quantity > 0,
        (MovementKind::Exit | MovementKind::Loss, [line]) => line.quantity < 0,
        (MovementKind::Adjustment, [_]) => true,
        (MovementKind::Transfer, [origin, destination]) => {
            origin.quantity < 0 && destination.quantity == -origin.quantity
        }
        (MovementKind::Reversal, [_]) => true,
        (MovementKind::Reversal, [first, second]) => first.quantity == -second.quantity,
        _ => false,
    };
    if numbered && shape {
        Ok(())
    } else {
        Err(invalid(
            "quantity",
            "As linhas não correspondem ao tipo do movimento.",
        ))
    }
}

fn check_transfer(
    purpose: Option<TransferPurpose>,
    origin: &MovementLine,
    destination: &MovementLine,
) -> Result<(), DomainError> {
    if origin.company_id != destination.company_id {
        return match purpose {
            None => Ok(()),
            Some(_) => Err(invalid(
                "transfer_purpose",
                "Uma transferência entre empresas não tem objetivo.",
            )),
        };
    }
    if origin.product_id != destination.product_id {
        return Err(invalid(
            "destination.product_id",
            "Na mesma empresa, a transferência é do mesmo produto.",
        ));
    }
    if origin.owner_id == destination.owner_id && origin.harvest_id == destination.harvest_id {
        return Err(invalid(
            "destination",
            "O destino precisa ter outro dono, outra safra, ou os dois.",
        ));
    }
    let same_harvest = origin.harvest_id == destination.harvest_id;
    let matches = match purpose {
        None => {
            return Err(invalid(
                "transfer_purpose",
                "Informe o objetivo da transferência.",
            ));
        }
        Some(TransferPurpose::Sale) => {
            origin.owner_id.is_none() && destination.owner_id.is_some() && same_harvest
        }
        Some(TransferPurpose::Purchase) => {
            origin.owner_id.is_some() && destination.owner_id.is_none() && same_harvest
        }
        Some(TransferPurpose::Correction) => true,
    };
    if matches {
        Ok(())
    } else {
        Err(invalid(
            "transfer_purpose",
            "O objetivo não corresponde aos donos e safras da transferência.",
        ))
    }
}

fn clean_reason(reason: Option<String>) -> Option<String> {
    reason
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty())
}

impl Movement {
    pub(crate) fn new(draft: MovementDraft, now: DateTime<Utc>) -> Result<Self, DomainError> {
        let now = micros(now);
        let occurred_at = micros(draft.occurred_at);
        if occurred_at > now {
            return Err(invalid(
                "occurred_at",
                "A data do movimento não pode ser no futuro.",
            ));
        }
        check_origin(draft.kind, draft.origin, draft.transfer_purpose)?;
        check_lines(draft.kind, &draft.lines)?;
        let reason = clean_reason(draft.reason);
        if matches!(draft.kind, MovementKind::Adjustment | MovementKind::Loss) && reason.is_none() {
            return Err(invalid("reason", "Informe o motivo."));
        }
        if draft.counterparty_id.is_some() && draft.kind != MovementKind::Exit {
            return Err(invalid(
                "counterparty_id",
                "O comprador só existe numa saída.",
            ));
        }
        if draft.used_in_harvest_id.is_some()
            && (draft.grain || !matches!(draft.kind, MovementKind::Exit | MovementKind::Loss))
        {
            return Err(invalid(
                "used_in_harvest_id",
                "Só a saída ou a perda de um produto que não é grão diz em que safra foi usado.",
            ));
        }
        match (draft.kind, draft.lines.as_slice()) {
            (MovementKind::Transfer, [origin, destination]) => {
                check_transfer(draft.transfer_purpose, origin, destination)?
            }
            (_, _) if draft.transfer_purpose.is_some() => {
                return Err(invalid(
                    "transfer_purpose",
                    "Só uma transferência tem objetivo.",
                ));
            }
            _ => {}
        }
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            kind: draft.kind,
            origin: draft.origin,
            transfer_purpose: draft.transfer_purpose,
            reason,
            counterparty_id: draft.counterparty_id,
            used_in_harvest_id: draft.used_in_harvest_id,
            occurred_at,
            created_at: now,
            lines: draft.lines,
            reversed_by: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        kind: MovementKind,
        origin: MovementOrigin,
        transfer_purpose: Option<TransferPurpose>,
        reason: Option<String>,
        counterparty_id: Option<Uuid>,
        used_in_harvest_id: Option<Uuid>,
        occurred_at: DateTime<Utc>,
        created_at: DateTime<Utc>,
        lines: Vec<MovementLine>,
    ) -> Result<Self, DomainError> {
        check_origin(kind, origin, transfer_purpose)?;
        check_lines(kind, &lines)?;
        Ok(Self {
            id,
            company_id,
            kind,
            origin,
            transfer_purpose,
            reason,
            counterparty_id,
            used_in_harvest_id,
            occurred_at,
            created_at,
            lines,
            reversed_by: None,
        })
    }

    pub(crate) fn reversal(&self, now: DateTime<Utc>) -> Self {
        let now = micros(now);
        Self {
            id: Uuid::now_v7(),
            company_id: self.company_id,
            kind: MovementKind::Reversal,
            origin: MovementOrigin::Reversal(self.id),
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: now,
            created_at: now,
            lines: self
                .lines
                .iter()
                .map(|l| MovementLine {
                    quantity: -l.quantity,
                    cost: -l.cost,
                    ..l.clone()
                })
                .collect(),
            reversed_by: None,
        }
    }

    pub(crate) fn with_reversed_by(mut self, reversed_by: Option<Uuid>) -> Self {
        self.reversed_by = reversed_by;
        self
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn kind(&self) -> MovementKind {
        self.kind
    }

    pub(crate) fn origin(&self) -> MovementOrigin {
        self.origin
    }

    pub(crate) fn transfer_purpose(&self) -> Option<TransferPurpose> {
        self.transfer_purpose
    }

    pub(crate) fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    pub(crate) fn counterparty_id(&self) -> Option<Uuid> {
        self.counterparty_id
    }

    pub(crate) fn used_in_harvest_id(&self) -> Option<Uuid> {
        self.used_in_harvest_id
    }

    pub(crate) fn occurred_at(&self) -> DateTime<Utc> {
        self.occurred_at
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub(crate) fn reversed_by(&self) -> Option<Uuid> {
        self.reversed_by
    }

    pub(crate) fn lines(&self) -> &[MovementLine] {
        &self.lines
    }

    pub(crate) fn assign_harvest(&mut self, harvest_id: Option<Uuid>) {
        if let Some(line) = self.lines.first_mut() {
            line.harvest_id = harvest_id;
        }
    }

    pub(crate) fn set_costs(&mut self, costs: &[i64]) {
        for (line, cost) in self.lines.iter_mut().zip(costs) {
            line.cost = *cost;
        }
    }

    pub(crate) fn is_reversible(&self) -> bool {
        match (self.kind, self.origin) {
            (MovementKind::Transfer, _) => matches!(
                self.transfer_purpose,
                Some(TransferPurpose::Purchase | TransferPurpose::Sale)
            ),
            (MovementKind::Entry, MovementOrigin::InputPurchase(_)) => true,
            _ => false,
        }
    }

    #[cfg(test)]
    pub(crate) fn touches(&self, company_id: Uuid) -> bool {
        self.lines.iter().any(|l| l.company_id == company_id)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn line(company_id: Uuid, product_id: Uuid, quantity: i64) -> MovementLine {
        MovementLine::new(1, company_id, product_id, None, None, quantity, 0)
    }

    pub(crate) fn draft(kind: MovementKind, lines: Vec<MovementLine>) -> MovementDraft {
        MovementDraft {
            company_id: lines[0].company_id,
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now() - chrono::Duration::minutes(1),
            grain: false,
            lines,
        }
    }

    fn transfer(
        purpose: Option<TransferPurpose>,
        origin_owner: Option<Uuid>,
        destination_owner: Option<Uuid>,
        destination_harvest: Option<Uuid>,
    ) -> Result<Movement, DomainError> {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();
        let mut draft = draft(
            MovementKind::Transfer,
            vec![
                MovementLine::new(1, company_id, product_id, origin_owner, None, -10, 0),
                MovementLine::new(
                    2,
                    company_id,
                    product_id,
                    destination_owner,
                    destination_harvest,
                    10,
                    0,
                ),
            ],
        );
        draft.transfer_purpose = purpose;
        Movement::new(draft, Utc::now())
    }

    fn invalid_field<T>(result: Result<T, DomainError>) -> Option<&'static str> {
        match result {
            Err(DomainError::Invalid { field, .. }) => Some(field),
            _ => None,
        }
    }

    #[test]
    fn an_entry_has_one_positive_line() {
        let company_id = Uuid::now_v7();
        let product_id = Uuid::now_v7();

        assert!(
            Movement::new(
                draft(MovementKind::Entry, vec![line(company_id, product_id, 5)]),
                Utc::now()
            )
            .is_ok()
        );
        assert_eq!(
            invalid_field(Movement::new(
                draft(MovementKind::Entry, vec![line(company_id, product_id, -5)]),
                Utc::now()
            )),
            Some("quantity")
        );
    }

    #[test]
    fn rejects_a_future_date() {
        let mut draft = draft(
            MovementKind::Entry,
            vec![line(Uuid::now_v7(), Uuid::now_v7(), 5)],
        );
        draft.occurred_at = Utc::now() + chrono::Duration::minutes(5);

        assert_eq!(
            invalid_field(Movement::new(draft, Utc::now())),
            Some("occurred_at")
        );
    }

    #[test]
    fn adjustment_and_loss_need_a_reason() {
        let lines = vec![line(Uuid::now_v7(), Uuid::now_v7(), -5)];
        let mut loss = draft(MovementKind::Loss, lines);
        loss.reason = Some("  ".into());

        assert_eq!(
            invalid_field(Movement::new(loss.clone(), Utc::now())),
            Some("reason")
        );
        loss.reason = Some(" Quebra técnica ".into());
        let movement = Movement::new(loss, Utc::now()).unwrap();
        assert_eq!(movement.reason(), Some("Quebra técnica"));
    }

    #[test]
    fn only_an_exit_has_a_counterparty_and_used_in_needs_a_non_grain_exit_or_loss() {
        let lines = vec![line(Uuid::now_v7(), Uuid::now_v7(), 5)];
        let mut entry = draft(MovementKind::Entry, lines.clone());
        entry.counterparty_id = Some(Uuid::now_v7());
        assert_eq!(
            invalid_field(Movement::new(entry, Utc::now())),
            Some("counterparty_id")
        );

        let mut exit = draft(
            MovementKind::Exit,
            vec![line(Uuid::now_v7(), Uuid::now_v7(), -5)],
        );
        exit.used_in_harvest_id = Some(Uuid::now_v7());
        assert!(Movement::new(exit.clone(), Utc::now()).is_ok());
        exit.grain = true;
        assert_eq!(
            invalid_field(Movement::new(exit, Utc::now())),
            Some("used_in_harvest_id")
        );
    }

    #[test]
    fn a_sale_goes_from_own_stock_to_a_partner_in_the_same_harvest() {
        let partner = Some(Uuid::now_v7());

        assert!(transfer(Some(TransferPurpose::Sale), None, partner, None).is_ok());
        assert_eq!(
            invalid_field(transfer(Some(TransferPurpose::Sale), partner, None, None)),
            Some("transfer_purpose")
        );
        assert_eq!(
            invalid_field(transfer(
                Some(TransferPurpose::Sale),
                None,
                partner,
                Some(Uuid::now_v7())
            )),
            Some("transfer_purpose")
        );
    }

    #[test]
    fn a_purchase_goes_from_a_partner_to_own_stock() {
        let partner = Some(Uuid::now_v7());

        assert!(transfer(Some(TransferPurpose::Purchase), partner, None, None).is_ok());
        assert!(transfer(Some(TransferPurpose::Purchase), None, partner, None).is_err());
    }

    #[test]
    fn a_transfer_inside_a_company_needs_a_purpose_and_a_different_destination() {
        let partner = Some(Uuid::now_v7());

        assert_eq!(
            invalid_field(transfer(None, None, partner, None)),
            Some("transfer_purpose")
        );
        assert_eq!(
            invalid_field(transfer(
                Some(TransferPurpose::Correction),
                partner,
                partner,
                None
            )),
            Some("destination")
        );
        assert!(
            transfer(
                Some(TransferPurpose::Correction),
                partner,
                partner,
                Some(Uuid::now_v7())
            )
            .is_ok()
        );
    }

    #[test]
    fn a_transfer_between_companies_has_no_purpose() {
        let product_id = Uuid::now_v7();
        let lines = vec![
            MovementLine::new(1, Uuid::now_v7(), product_id, None, None, -10, 0),
            MovementLine::new(2, Uuid::now_v7(), Uuid::now_v7(), None, None, 10, 0),
        ];
        let mut between = draft(MovementKind::Transfer, lines);

        assert!(Movement::new(between.clone(), Utc::now()).is_ok());
        between.transfer_purpose = Some(TransferPurpose::Correction);
        assert_eq!(
            invalid_field(Movement::new(between, Utc::now())),
            Some("transfer_purpose")
        );
    }

    #[test]
    fn a_manual_movement_is_never_a_reversal() {
        let mut reversal = draft(
            MovementKind::Reversal,
            vec![line(Uuid::now_v7(), Uuid::now_v7(), 5)],
        );
        assert_eq!(
            invalid_field(Movement::new(reversal.clone(), Utc::now())),
            Some("origin")
        );
        reversal.origin = MovementOrigin::Reversal(Uuid::now_v7());
        assert!(Movement::new(reversal, Utc::now()).is_ok());
    }

    #[test]
    fn reversal_flips_the_lines_and_their_costs() {
        let partner = Some(Uuid::now_v7());
        let mut sale = transfer(Some(TransferPurpose::Sale), None, partner, None).unwrap();
        sale.set_costs(&[-300, 300]);

        let reversal = sale.reversal(Utc::now());

        assert_eq!(reversal.kind(), MovementKind::Reversal);
        assert_eq!(reversal.origin(), MovementOrigin::Reversal(sale.id()));
        assert_eq!(reversal.lines()[0].quantity, 10);
        assert_eq!(reversal.lines()[0].cost, 300);
        assert_eq!(reversal.lines()[1].quantity, -10);
        assert_eq!(reversal.lines()[1].cost, -300);
        assert!(sale.is_reversible());
        assert!(!reversal.is_reversible());
    }

    #[test]
    fn a_correction_is_not_reversible() {
        let correction = transfer(
            Some(TransferPurpose::Correction),
            None,
            Some(Uuid::now_v7()),
            None,
        )
        .unwrap();

        assert!(!correction.is_reversible());
    }
}
