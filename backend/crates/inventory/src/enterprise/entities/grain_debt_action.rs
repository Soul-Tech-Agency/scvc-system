use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;

const SACK_GRAMS: i128 = 60_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BoardPriceReference {
    pub board_price_id: Option<Uuid>,
    pub price_per_sack: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrainDebtActionTerms {
    Charge {
        price_per_sack: i64,
        due_on: Option<NaiveDate>,
        reference: BoardPriceReference,
    },
    Waive {
        reason: String,
        reference: BoardPriceReference,
    },
    Offset {
        from_harvest_id: Option<Uuid>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainDebtActionReversal {
    pub movement_id: Uuid,
    pub reversed_by: Uuid,
    pub reversed_at: DateTime<Utc>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainDebtActionRecord {
    pub id: Uuid,
    pub kind: GrainDebtActionKind,
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub from_harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub price_per_sack: Option<i64>,
    pub due_on: Option<NaiveDate>,
    pub reference_board_price_id: Option<Uuid>,
    pub reference_price_per_sack: Option<i64>,
    pub reason: Option<String>,
    pub movement_id: Uuid,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub reversal: Option<GrainDebtActionReversal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrainDebtAction {
    id: Uuid,
    owner_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
    quantity: i64,
    terms: GrainDebtActionTerms,
    movement_id: Uuid,
    created_by: Uuid,
    created_at: DateTime<Utc>,
    reversal: Option<GrainDebtActionReversal>,
}

fn invalid(field: &'static str, message: &str) -> DomainError {
    DomainError::Invalid {
        field,
        message: message.to_string(),
    }
}

pub fn sacks_value(quantity: i64, price_per_sack: i64) -> Option<i64> {
    let cents = i128::from(quantity).checked_mul(i128::from(price_per_sack))?;
    i64::try_from((cents + SACK_GRAMS / 2).div_euclid(SACK_GRAMS)).ok()
}

impl GrainDebtAction {
    pub fn restore(record: GrainDebtActionRecord) -> Result<Self, DomainError> {
        if record.quantity <= 0 {
            return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
        }
        if record.reversal.as_ref().is_some_and(|reversal| {
            reversal.reason.is_some() != (record.kind == GrainDebtActionKind::Waive)
        }) {
            return Err(invalid(
                "reversal_reason",
                "Só o estorno de um «Não cobrar» tem motivo.",
            ));
        }
        let reference = BoardPriceReference {
            board_price_id: record.reference_board_price_id,
            price_per_sack: record.reference_price_per_sack,
        };
        let terms = match record.kind {
            GrainDebtActionKind::Charge => match (record.price_per_sack, record.reason) {
                (Some(price_per_sack), None) if record.from_harvest_id.is_none() => {
                    GrainDebtActionTerms::Charge {
                        price_per_sack,
                        due_on: record.due_on,
                        reference,
                    }
                }
                _ => return Err(invalid("kind", "A cobrança tem preço e não tem motivo.")),
            },
            GrainDebtActionKind::Waive => match (record.reason, record.price_per_sack) {
                (Some(reason), None)
                    if record.from_harvest_id.is_none() && record.due_on.is_none() =>
                {
                    GrainDebtActionTerms::Waive { reason, reference }
                }
                _ => {
                    return Err(invalid(
                        "kind",
                        "O «Não cobrar» tem motivo e não tem preço.",
                    ));
                }
            },
            GrainDebtActionKind::Offset => {
                if record.from_harvest_id == record.harvest_id
                    || record.price_per_sack.is_some()
                    || record.reason.is_some()
                    || record.due_on.is_some()
                    || reference != BoardPriceReference::default()
                {
                    return Err(invalid(
                        "kind",
                        "O abatimento leva o grão de outra safra, sem preço nem motivo.",
                    ));
                }
                GrainDebtActionTerms::Offset {
                    from_harvest_id: record.from_harvest_id,
                }
            }
        };
        Ok(Self {
            id: record.id,
            owner_id: record.owner_id,
            product_id: record.product_id,
            harvest_id: record.harvest_id,
            quantity: record.quantity,
            terms,
            movement_id: record.movement_id,
            created_by: record.created_by,
            created_at: record.created_at,
            reversal: record.reversal,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn kind(&self) -> GrainDebtActionKind {
        match self.terms {
            GrainDebtActionTerms::Charge { .. } => GrainDebtActionKind::Charge,
            GrainDebtActionTerms::Waive { .. } => GrainDebtActionKind::Waive,
            GrainDebtActionTerms::Offset { .. } => GrainDebtActionKind::Offset,
        }
    }

    pub fn owner_id(&self) -> Uuid {
        self.owner_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn movement_id(&self) -> Uuid {
        self.movement_id
    }

    pub fn created_by(&self) -> Uuid {
        self.created_by
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn reversal(&self) -> Option<&GrainDebtActionReversal> {
        self.reversal.as_ref()
    }

    pub fn source_harvest_id(&self) -> Option<Uuid> {
        match self.terms {
            GrainDebtActionTerms::Offset { from_harvest_id } => from_harvest_id,
            _ => None,
        }
    }

    pub fn price_per_sack(&self) -> Option<i64> {
        match self.terms {
            GrainDebtActionTerms::Charge { price_per_sack, .. } => Some(price_per_sack),
            _ => None,
        }
    }

    pub fn reason(&self) -> Option<&str> {
        match &self.terms {
            GrainDebtActionTerms::Waive { reason, .. } => Some(reason),
            _ => None,
        }
    }

    pub fn reference(&self) -> BoardPriceReference {
        match self.terms {
            GrainDebtActionTerms::Charge { reference, .. }
            | GrainDebtActionTerms::Waive { reference, .. } => reference,
            GrainDebtActionTerms::Offset { .. } => BoardPriceReference::default(),
        }
    }

    pub fn value(&self) -> Option<i64> {
        self.price_per_sack()
            .and_then(|price| sacks_value(self.quantity, price))
    }

    pub fn reference_value(&self) -> Option<i64> {
        match self.terms {
            GrainDebtActionTerms::Waive { reference, .. } => reference
                .price_per_sack
                .and_then(|price| sacks_value(self.quantity, price)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(kind: GrainDebtActionKind) -> GrainDebtActionRecord {
        GrainDebtActionRecord {
            id: Uuid::now_v7(),
            kind,
            owner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: Some(Uuid::now_v7()),
            from_harvest_id: None,
            quantity: 6_000_000,
            price_per_sack: None,
            due_on: None,
            reference_board_price_id: None,
            reference_price_per_sack: None,
            reason: None,
            movement_id: Uuid::now_v7(),
            created_by: Uuid::now_v7(),
            created_at: Utc::now(),
            reversal: None,
        }
    }

    fn charge() -> GrainDebtActionRecord {
        GrainDebtActionRecord {
            price_per_sack: Some(6_000),
            ..record(GrainDebtActionKind::Charge)
        }
    }

    fn waive() -> GrainDebtActionRecord {
        GrainDebtActionRecord {
            reason: Some("Acordo com o produtor".to_string()),
            reference_board_price_id: Some(Uuid::now_v7()),
            reference_price_per_sack: Some(12_345),
            ..record(GrainDebtActionKind::Waive)
        }
    }

    #[test]
    fn a_charge_has_a_price_and_its_receivable_rounds_half_up_per_sack() {
        let action = GrainDebtAction::restore(GrainDebtActionRecord {
            quantity: 30_001,
            price_per_sack: Some(6_000),
            ..charge()
        })
        .unwrap();

        assert_eq!(action.kind(), GrainDebtActionKind::Charge);
        assert_eq!(action.value(), Some(3_000));
        assert_eq!(action.reference_value(), None);
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                price_per_sack: None,
                ..charge()
            })
            .is_err()
        );
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reason: Some("Acordo com o produtor".to_string()),
                ..charge()
            })
            .is_err()
        );
    }

    #[test]
    fn a_waiver_has_a_reason_no_price_and_values_its_reference_price() {
        let action = GrainDebtAction::restore(waive()).unwrap();

        assert_eq!(action.reason(), Some("Acordo com o produtor"));
        assert_eq!(action.price_per_sack(), None);
        assert_eq!(action.value(), None);
        assert_eq!(action.reference_value(), Some(1_234_500));
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reason: None,
                ..waive()
            })
            .is_err()
        );
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                price_per_sack: Some(1),
                ..waive()
            })
            .is_err()
        );
    }

    #[test]
    fn a_waiver_without_a_board_price_has_no_reference_value() {
        let action = GrainDebtAction::restore(GrainDebtActionRecord {
            reference_board_price_id: None,
            reference_price_per_sack: None,
            ..waive()
        })
        .unwrap();

        assert_eq!(action.reference_value(), None);
    }

    #[test]
    fn an_offset_comes_from_another_harvest_without_price_reason_or_reference() {
        let offset = record(GrainDebtActionKind::Offset);
        let action = GrainDebtAction::restore(offset.clone()).unwrap();

        assert_eq!(action.source_harvest_id(), None);
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                from_harvest_id: offset.harvest_id,
                ..offset.clone()
            })
            .is_err()
        );
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reference_price_per_sack: Some(1),
                ..offset
            })
            .is_err()
        );
    }

    #[test]
    fn only_the_reversal_of_a_waiver_has_a_reason() {
        let reversal = GrainDebtActionReversal {
            movement_id: Uuid::now_v7(),
            reversed_by: Uuid::now_v7(),
            reversed_at: Utc::now(),
            reason: Some("Lançado por engano".to_string()),
        };

        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reversal: Some(reversal.clone()),
                ..waive()
            })
            .is_ok()
        );
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reversal: Some(reversal.clone()),
                ..charge()
            })
            .is_err()
        );
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                reversal: Some(GrainDebtActionReversal {
                    reason: None,
                    ..reversal
                }),
                ..waive()
            })
            .is_err()
        );
    }

    #[test]
    fn the_quantity_is_above_zero() {
        assert!(
            GrainDebtAction::restore(GrainDebtActionRecord {
                quantity: 0,
                ..charge()
            })
            .is_err()
        );
    }

    #[test]
    fn a_value_that_overflows_is_none() {
        assert_eq!(sacks_value(i64::MAX, i64::MAX), None);
        assert_eq!(sacks_value(60_000, 6_000), Some(6_000));
        assert_eq!(sacks_value(29_999, 2), Some(1));
        assert_eq!(sacks_value(30_000, 1), Some(1));
        assert_eq!(sacks_value(90_000, 1), Some(2));
    }
}
