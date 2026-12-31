use chrono::{DateTime, Days, NaiveDate, Utc};
use shared_kernel::DomainError;
use shared_kernel::value_objects::capped_money;
use uuid::Uuid;

use crate::enterprise::value_objects::grain_debt_action_kind::GrainDebtActionKind;

const SACK_GRAMS: i128 = 60_000;
const DUE_DAYS_AHEAD: u64 = 365;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargeDraft {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub price_per_sack: i64,
    pub due_on: Option<NaiveDate>,
    pub charged_on: NaiveDate,
    pub reference: BoardPriceReference,
    pub movement_id: Uuid,
    pub created_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OffsetDraft {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub from_harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub movement_id: Uuid,
    pub created_by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaiveDraft {
    pub id: Uuid,
    pub owner_id: Uuid,
    pub product_id: Uuid,
    pub harvest_id: Option<Uuid>,
    pub quantity: i64,
    pub reason: String,
    pub reference: BoardPriceReference,
    pub movement_id: Uuid,
    pub created_by: Uuid,
}

pub fn check_charge(
    quantity: i64,
    price_per_sack: i64,
    due_on: Option<NaiveDate>,
    charged_on: NaiveDate,
) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
    }
    if price_per_sack <= 0 {
        return Err(invalid("price_per_sack", "Informe o preço por saca."));
    }
    capped_money("price_per_sack", price_per_sack)?;
    let value = sacks_value(quantity, price_per_sack).ok_or_else(|| {
        invalid(
            "price_per_sack",
            "O valor da cobrança passa do limite que o sistema comporta.",
        )
    })?;
    capped_money("price_per_sack", value)?;
    if value < 1 {
        return Err(DomainError::Rule {
            code: "grain_debt_charge_value_too_small",
            message: "O valor da cobrança da dívida de grão fica abaixo de R$ 0,01.".to_string(),
        });
    }
    if let Some(due_on) = due_on {
        if due_on < charged_on {
            return Err(invalid(
                "due_on",
                "O vencimento não pode ser antes da data da cobrança.",
            ));
        }
        let last = charged_on
            .checked_add_days(Days::new(DUE_DAYS_AHEAD))
            .unwrap_or(charged_on);
        if due_on > last {
            return Err(invalid(
                "due_on",
                &format!("O vencimento pode ser até {}.", last.format("%d/%m/%Y")),
            ));
        }
    }
    Ok(())
}

impl GrainDebtAction {
    pub fn charge(draft: ChargeDraft, created_at: DateTime<Utc>) -> Result<Self, DomainError> {
        check_charge(
            draft.quantity,
            draft.price_per_sack,
            draft.due_on,
            draft.charged_on,
        )?;
        Self::restore(GrainDebtActionRecord {
            id: draft.id,
            kind: GrainDebtActionKind::Charge,
            owner_id: draft.owner_id,
            product_id: draft.product_id,
            harvest_id: draft.harvest_id,
            from_harvest_id: None,
            quantity: draft.quantity,
            price_per_sack: Some(draft.price_per_sack),
            due_on: draft.due_on,
            reference_board_price_id: draft.reference.board_price_id,
            reference_price_per_sack: draft.reference.price_per_sack,
            reason: None,
            movement_id: draft.movement_id,
            created_by: draft.created_by,
            created_at,
            reversal: None,
        })
    }

    pub fn offset(draft: OffsetDraft, created_at: DateTime<Utc>) -> Result<Self, DomainError> {
        Self::restore(GrainDebtActionRecord {
            id: draft.id,
            kind: GrainDebtActionKind::Offset,
            owner_id: draft.owner_id,
            product_id: draft.product_id,
            harvest_id: draft.harvest_id,
            from_harvest_id: draft.from_harvest_id,
            quantity: draft.quantity,
            price_per_sack: None,
            due_on: None,
            reference_board_price_id: None,
            reference_price_per_sack: None,
            reason: None,
            movement_id: draft.movement_id,
            created_by: draft.created_by,
            created_at,
            reversal: None,
        })
    }

    pub fn waive(draft: WaiveDraft, created_at: DateTime<Utc>) -> Result<Self, DomainError> {
        Self::restore(GrainDebtActionRecord {
            id: draft.id,
            kind: GrainDebtActionKind::Waive,
            owner_id: draft.owner_id,
            product_id: draft.product_id,
            harvest_id: draft.harvest_id,
            from_harvest_id: None,
            quantity: draft.quantity,
            price_per_sack: None,
            due_on: None,
            reference_board_price_id: draft.reference.board_price_id,
            reference_price_per_sack: draft.reference.price_per_sack,
            reason: Some(draft.reason),
            movement_id: draft.movement_id,
            created_by: draft.created_by,
            created_at,
            reversal: None,
        })
    }

    pub fn due_on(&self) -> Option<NaiveDate> {
        match self.terms {
            GrainDebtActionTerms::Charge { due_on, .. } => due_on,
            _ => None,
        }
    }

    pub fn restore(record: GrainDebtActionRecord) -> Result<Self, DomainError> {
        if record.quantity <= 0 {
            return Err(invalid("quantity", "A quantidade deve ser maior que zero."));
        }
        if record.reversal.as_ref().is_some_and(|reversal| {
            reversal.reason.is_none() && record.kind == GrainDebtActionKind::Waive
        }) {
            return Err(invalid(
                "reversal_reason",
                "O estorno de um «Não cobrar» tem motivo.",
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
    fn the_reversal_of_a_waiver_needs_a_reason_and_that_of_a_charge_may_have_one() {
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
            .is_ok()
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

    fn draft(quantity: i64, price_per_sack: i64, due_on: Option<&str>) -> ChargeDraft {
        ChargeDraft {
            id: Uuid::now_v7(),
            owner_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            harvest_id: None,
            quantity,
            price_per_sack,
            due_on: due_on.map(|text| text.parse().unwrap()),
            charged_on: "2026-12-16".parse().unwrap(),
            reference: BoardPriceReference::default(),
            movement_id: Uuid::now_v7(),
            created_by: Uuid::now_v7(),
        }
    }

    fn field_of(result: Result<GrainDebtAction, DomainError>) -> &'static str {
        match result {
            Err(DomainError::Invalid { field, .. }) => field,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    #[test]
    fn a_charge_keeps_its_price_due_date_and_reference() {
        let reference = BoardPriceReference {
            board_price_id: Some(Uuid::now_v7()),
            price_per_sack: Some(6_500),
        };
        let action = GrainDebtAction::charge(
            ChargeDraft {
                reference,
                ..draft(6_000_000, 6_000, Some("2027-01-15"))
            },
            Utc::now(),
        )
        .unwrap();

        assert_eq!(action.kind(), GrainDebtActionKind::Charge);
        assert_eq!(action.price_per_sack(), Some(6_000));
        assert_eq!(action.value(), Some(600_000));
        assert_eq!(action.due_on(), "2027-01-15".parse().ok());
        assert_eq!(action.reference(), reference);
    }

    #[test]
    fn a_charge_needs_a_quantity_and_a_price_above_zero() {
        assert_eq!(
            field_of(GrainDebtAction::charge(draft(0, 6_000, None), Utc::now())),
            "quantity"
        );
        assert_eq!(
            field_of(GrainDebtAction::charge(draft(60_000, 0, None), Utc::now())),
            "price_per_sack"
        );
        assert_eq!(
            field_of(GrainDebtAction::charge(draft(60_000, -1, None), Utc::now())),
            "price_per_sack"
        );
    }

    #[test]
    fn a_charge_price_is_capped_and_its_value_never_overflows() {
        assert_eq!(
            field_of(GrainDebtAction::charge(
                draft(60_000, 10_000_000_000_001, None),
                Utc::now()
            )),
            "price_per_sack"
        );
        assert_eq!(
            field_of(GrainDebtAction::charge(
                draft(i64::MAX, 10_000_000_000_000, None),
                Utc::now()
            )),
            "price_per_sack"
        );
    }

    #[test]
    fn a_charge_worth_less_than_a_cent_is_refused() {
        assert!(matches!(
            GrainDebtAction::charge(draft(29_999, 1, None), Utc::now()),
            Err(DomainError::Rule {
                code: "grain_debt_charge_value_too_small",
                ..
            })
        ));
        assert!(GrainDebtAction::charge(draft(30_000, 1, None), Utc::now()).is_ok());
    }

    #[test]
    fn the_due_date_goes_from_the_charge_date_to_a_year_after() {
        assert!(
            GrainDebtAction::charge(draft(60_000, 6_000, Some("2026-12-16")), Utc::now()).is_ok()
        );
        assert!(
            GrainDebtAction::charge(draft(60_000, 6_000, Some("2027-12-16")), Utc::now()).is_ok()
        );
        assert_eq!(
            field_of(GrainDebtAction::charge(
                draft(60_000, 6_000, Some("2026-12-15")),
                Utc::now()
            )),
            "due_on"
        );
        let Err(DomainError::Invalid { message, .. }) =
            GrainDebtAction::charge(draft(60_000, 6_000, Some("2027-12-17")), Utc::now())
        else {
            panic!("expected invalid");
        };
        assert_eq!(message, "O vencimento pode ser até 16/12/2027.");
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
