use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::entities::title::planting_not_allowed;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::text::DESCRIPTION;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaction {
    id: Uuid,
    company_id: Uuid,
    account_id: Uuid,
    direction: CashDirection,
    amount: i64,
    occurred_on: NaiveDate,
    description: String,
    origin: TransactionOrigin,
    planting_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    reversal_reason: Option<String>,
}

pub struct TransactionDraft<'a> {
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub direction: CashDirection,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: &'a str,
    pub origin: TransactionOrigin,
}

pub struct TransactionRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub account_id: Uuid,
    pub direction: CashDirection,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: String,
    pub origin: TransactionOrigin,
    pub planting_id: Option<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
    pub reversal_reason: Option<String>,
}

pub struct TransactionCorrection<'a> {
    pub account_id: Uuid,
    pub amount: i64,
    pub occurred_on: NaiveDate,
    pub description: &'a str,
    pub category_id: Uuid,
    pub planting_id: Option<Uuid>,
}

pub fn other_shape(field: &'static str) -> DomainError {
    DomainError::Invalid {
        field,
        message: "Este campo não vale para este tipo de lançamento.".to_string(),
    }
}

fn check_amount(amount: i64) -> Result<(), DomainError> {
    if amount <= 0 {
        return Err(DomainError::Invalid {
            field: "amount",
            message: "O valor deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Transaction {
    pub fn new(draft: TransactionDraft<'_>) -> Result<Self, DomainError> {
        check_amount(draft.amount)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            account_id: draft.account_id,
            direction: draft.direction,
            amount: draft.amount,
            occurred_on: draft.occurred_on,
            // Only these two are typed; the others copy a saved title or expense.
            description: match draft.origin {
                TransactionOrigin::Manual(_) | TransactionOrigin::Transfer(_) => {
                    DESCRIPTION.required(draft.description)?
                }
                _ => DESCRIPTION.stored_required(draft.description)?,
            },
            origin: draft.origin,
            planting_id: None,
            version: 0,
            created_at: Utc::now(),
            deleted_at: None,
            reversal_reason: None,
        })
    }

    /// This transaction as `registered` first saved it, without its later corrections.
    pub fn as_registered(&self, registered: Self) -> Self {
        Self {
            id: self.id,
            created_at: self.created_at,
            ..registered
        }
    }

    pub fn restore(record: TransactionRecord) -> Result<Self, DomainError> {
        check_amount(record.amount)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            account_id: record.account_id,
            direction: record.direction,
            amount: record.amount,
            occurred_on: record.occurred_on,
            description: DESCRIPTION.stored_required(&record.description)?,
            origin: record.origin,
            planting_id: record.planting_id,
            version: record.version,
            created_at: record.created_at,
            deleted_at: record.deleted_at,
            reversal_reason: record.reversal_reason,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn account_id(&self) -> Uuid {
        self.account_id
    }

    pub fn direction(&self) -> CashDirection {
        self.direction
    }

    pub fn amount(&self) -> i64 {
        self.amount
    }

    #[cfg(test)]
    pub fn signed_amount(&self) -> i64 {
        self.amount * self.direction.sign()
    }

    pub fn occurred_on(&self) -> NaiveDate {
        self.occurred_on
    }

    pub fn description(&self) -> &str {
        &self.description
    }

    /// Only for what is answered: `correct` changes what is saved.
    pub fn describe(&mut self, description: &str) -> Result<(), DomainError> {
        self.description = DESCRIPTION.required(description)?;
        Ok(())
    }

    pub fn origin(&self) -> TransactionOrigin {
        self.origin
    }

    pub fn planting_id(&self) -> Option<Uuid> {
        self.planting_id
    }

    pub fn plant(&mut self, planting_id: Option<Uuid>) -> Result<(), DomainError> {
        let manual = matches!(self.origin, TransactionOrigin::Manual(_));
        if planting_id.is_some() && (self.direction != CashDirection::Out || !manual) {
            return Err(planting_not_allowed());
        }
        self.planting_id = planting_id;
        Ok(())
    }

    pub fn version(&self) -> i64 {
        self.version
    }

    #[cfg(test)]
    pub fn next_version(mut self) -> Self {
        self.version += 1;
        self
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn deleted_at(&self) -> Option<DateTime<Utc>> {
        self.deleted_at
    }

    #[cfg(test)]
    pub fn is_removed(&self) -> bool {
        self.deleted_at.is_some()
    }

    pub fn remove(&mut self) {
        if self.deleted_at.is_none() {
            self.deleted_at = Some(Utc::now());
        }
    }

    /// Why a person reversed it: `None` when nobody said.
    pub fn reversal_reason(&self) -> Option<&str> {
        self.reversal_reason.as_deref()
    }

    pub fn reverse(&mut self, reason: Option<String>) {
        if self.deleted_at.is_none() {
            self.remove();
            self.reversal_reason = reason;
        }
    }

    pub fn correct(&mut self, correction: TransactionCorrection<'_>) -> Result<bool, DomainError> {
        if !matches!(self.origin, TransactionOrigin::Manual(_)) {
            return Err(other_shape("origin"));
        }
        check_amount(correction.amount)?;
        let mut corrected = Self {
            account_id: correction.account_id,
            amount: correction.amount,
            occurred_on: correction.occurred_on,
            description: DESCRIPTION.required(correction.description)?,
            origin: TransactionOrigin::Manual(correction.category_id),
            ..self.clone()
        };
        corrected.plant(correction.planting_id)?;
        let changed = corrected != *self;
        *self = corrected;
        Ok(changed)
    }

    pub fn correct_transfer_side(
        &mut self,
        account_id: Uuid,
        amount: i64,
        occurred_on: NaiveDate,
        description: &str,
    ) -> Result<bool, DomainError> {
        if !matches!(self.origin, TransactionOrigin::Transfer(_)) {
            return Err(other_shape("origin"));
        }
        check_amount(amount)?;
        let corrected = Self {
            account_id,
            amount,
            occurred_on,
            description: DESCRIPTION.required(description)?,
            ..self.clone()
        };
        let changed = corrected != *self;
        *self = corrected;
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(amount: i64, description: &str) -> TransactionDraft<'_> {
        TransactionDraft {
            company_id: Uuid::now_v7(),
            account_id: Uuid::now_v7(),
            direction: CashDirection::Out,
            amount,
            occurred_on: "2026-03-10".parse().unwrap(),
            description,
            origin: TransactionOrigin::Manual(Uuid::now_v7()),
        }
    }

    #[test]
    fn a_transaction_has_a_positive_amount_and_a_description() {
        let transaction = Transaction::new(draft(15_000, " Conta de luz ")).unwrap();

        assert_eq!(transaction.description(), "Conta de luz");
        assert_eq!(transaction.signed_amount(), -15_000);
        assert!(matches!(
            Transaction::new(draft(0, "Luz")),
            Err(DomainError::Invalid {
                field: "amount",
                ..
            })
        ));
        assert!(matches!(
            Transaction::new(draft(1, "  ")),
            Err(DomainError::Invalid {
                field: "description",
                ..
            })
        ));
    }

    #[test]
    fn removing_keeps_the_first_time() {
        let mut transaction = Transaction::new(draft(1, "Luz")).unwrap();
        transaction.remove();
        let first = transaction.deleted_at();
        transaction.remove();

        assert!(transaction.is_removed());
        assert_eq!(transaction.deleted_at(), first);
    }

    #[test]
    fn a_reversal_keeps_its_first_reason() {
        let mut transaction = Transaction::new(draft(1, "Luz")).unwrap();

        transaction.reverse(Some("Digitado duas vezes.".to_string()));
        transaction.reverse(Some("Outro motivo.".to_string()));

        assert!(transaction.is_removed());
        assert_eq!(transaction.reversal_reason(), Some("Digitado duas vezes."));
    }

    fn correction(amount: i64, description: &str) -> TransactionCorrection<'_> {
        TransactionCorrection {
            account_id: Uuid::now_v7(),
            amount,
            occurred_on: "2026-10-12".parse().unwrap(),
            description,
            category_id: Uuid::now_v7(),
            planting_id: None,
        }
    }

    #[test]
    fn a_manual_correction_keeps_the_id_the_direction_and_the_version() {
        let mut transaction = Transaction::new(draft(85_000, "Conta de energia")).unwrap();
        let before = transaction.clone();
        let fix = correction(58_000, " Conserto do secador ");
        let (account_id, category_id) = (fix.account_id, fix.category_id);

        assert!(transaction.correct(fix).unwrap());

        assert_eq!(transaction.id(), before.id());
        assert_eq!(transaction.direction(), CashDirection::Out);
        assert_eq!(transaction.version(), before.version());
        assert_eq!(transaction.account_id(), account_id);
        assert_eq!(transaction.amount(), 58_000);
        assert_eq!(transaction.description(), "Conserto do secador");
        assert_eq!(transaction.origin(), TransactionOrigin::Manual(category_id));
        let same = TransactionCorrection {
            account_id,
            amount: 58_000,
            occurred_on: transaction.occurred_on(),
            description: "Conserto do secador",
            category_id,
            planting_id: None,
        };
        assert!(!transaction.correct(same).unwrap());
    }

    #[test]
    fn a_manual_correction_checks_like_a_new_transaction_and_holds_the_planting_rule() {
        let mut out = Transaction::new(draft(1, "Luz")).unwrap();
        let before = out.clone();
        for (fix, field) in [
            (correction(0, "Luz"), "amount"),
            (correction(1, "  "), "description"),
        ] {
            match out.correct(fix) {
                Err(DomainError::Invalid { field: got, .. }) => assert_eq!(got, field),
                other => panic!("expected invalid {field}, got {other:?}"),
            }
            assert_eq!(out, before);
        }
        let planting = Some(Uuid::now_v7());
        assert!(
            out.correct(TransactionCorrection {
                planting_id: planting,
                ..correction(1, "Pulverização")
            })
            .unwrap()
        );
        assert_eq!(out.planting_id(), planting);

        let mut incoming = Transaction::new(TransactionDraft {
            direction: CashDirection::In,
            ..draft(1, "Venda")
        })
        .unwrap();
        assert!(matches!(
            incoming.correct(TransactionCorrection {
                planting_id: planting,
                ..correction(1, "Venda")
            }),
            Err(DomainError::Invalid {
                field: "planting_id",
                ..
            })
        ));
    }

    #[test]
    fn a_transfer_side_is_corrected_only_as_a_transfer_side() {
        let mut side = Transaction::new(TransactionDraft {
            origin: TransactionOrigin::Transfer(Uuid::now_v7()),
            ..draft(500_000, "Transferência")
        })
        .unwrap();
        let account_id = Uuid::now_v7();

        assert!(
            side.correct_transfer_side(
                account_id,
                450_000,
                "2026-10-11".parse().unwrap(),
                "Retirada"
            )
            .unwrap()
        );
        assert_eq!(side.account_id(), account_id);
        assert_eq!(side.amount(), 450_000);
        assert!(side.correct(correction(1, "x")).is_err());

        let mut manual = Transaction::new(draft(1, "Luz")).unwrap();
        assert!(
            manual
                .correct_transfer_side(account_id, 1, "2026-10-11".parse().unwrap(), "x")
                .is_err()
        );
    }

    #[test]
    fn only_a_manual_out_takes_a_planting() {
        let planting = Some(Uuid::now_v7());
        let mut out = Transaction::new(draft(1, "Pulverização")).unwrap();
        out.plant(planting).unwrap();
        assert_eq!(out.planting_id(), planting);

        let not_allowed = [
            TransactionDraft {
                direction: CashDirection::In,
                ..draft(1, "Venda")
            },
            TransactionDraft {
                origin: TransactionOrigin::Settlement(Uuid::now_v7()),
                ..draft(1, "Baixa")
            },
            TransactionDraft {
                origin: TransactionOrigin::Transfer(Uuid::now_v7()),
                ..draft(1, "Transferência")
            },
        ];
        for draft in not_allowed {
            let mut transaction = Transaction::new(draft).unwrap();
            assert!(matches!(
                transaction.plant(planting),
                Err(DomainError::Invalid {
                    field: "planting_id",
                    ..
                })
            ));
            transaction.plant(None).unwrap();
        }
    }

    #[test]
    fn a_saved_long_description_is_read_and_copied_but_not_typed() {
        let saved = Transaction::new(draft(1, "Luz")).unwrap();
        let long = "é".repeat(10_000);

        let restored = Transaction::restore(TransactionRecord {
            id: saved.id,
            company_id: saved.company_id,
            account_id: saved.account_id,
            direction: saved.direction,
            amount: saved.amount,
            occurred_on: saved.occurred_on,
            description: long.clone(),
            origin: saved.origin,
            planting_id: saved.planting_id,
            version: saved.version,
            created_at: saved.created_at,
            deleted_at: saved.deleted_at,
            reversal_reason: None,
        })
        .unwrap();
        let copied = Transaction::new(TransactionDraft {
            origin: TransactionOrigin::Settlement(Uuid::now_v7()),
            ..draft(1, &long)
        })
        .unwrap();

        assert_eq!(restored.description(), long);
        assert_eq!(copied.description(), long);
        assert!(Transaction::new(draft(1, &"a".repeat(10_001))).is_err());
    }
}
