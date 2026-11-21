use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use super::{non_negative, positive};
use crate::enterprise::value_objects::CommercialStatus;
use crate::enterprise::value_objects::brasilia;
use crate::enterprise::value_objects::money::value_of;
use crate::enterprise::value_objects::rules::withdrawal_not_open;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WithdrawalCharge {
    fee_per_sack: i64,
    value: i64,
}

impl WithdrawalCharge {
    pub(crate) fn new(quantity: i64, fee_per_sack: i64) -> Result<Self, DomainError> {
        let fee_per_sack = non_negative("fee_per_sack", fee_per_sack)?;
        let value = value_of(quantity, fee_per_sack)
            .ok_or_else(|| DomainError::invalid("fee_per_sack", "Valor grande demais."))?;
        Ok(Self {
            fee_per_sack,
            value,
        })
    }

    pub(crate) fn restore(fee_per_sack: i64, value: i64) -> Result<Self, DomainError> {
        Ok(Self {
            fee_per_sack: non_negative("fee_per_sack", fee_per_sack)?,
            value: non_negative("value", value)?,
        })
    }

    pub(crate) fn fee_per_sack(&self) -> i64 {
        self.fee_per_sack
    }

    pub(crate) fn value(&self) -> i64 {
        self.value
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WithdrawalDraft {
    pub(crate) movement_id: Uuid,
    pub(crate) ticket_id: Option<Uuid>,
    pub(crate) producer_id: Uuid,
    pub(crate) product_id: Uuid,
    pub(crate) quantity: i64,
    pub(crate) withdrawn_on: NaiveDate,
    pub(crate) harvest_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Withdrawal {
    id: Uuid,
    company_id: Uuid,
    draft: WithdrawalDraft,
    charge: Option<WithdrawalCharge>,
    status: CommercialStatus,
    version: i64,
    created_at: DateTime<Utc>,
}

impl Withdrawal {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        company_id: Uuid,
        movement_id: Uuid,
        ticket_id: Option<Uuid>,
        producer_id: Uuid,
        product_id: Uuid,
        quantity: i64,
        occurred_at: DateTime<Utc>,
        harvest_id: Option<Uuid>,
    ) -> Result<Self, DomainError> {
        let draft = WithdrawalDraft {
            movement_id,
            ticket_id,
            producer_id,
            product_id,
            quantity,
            withdrawn_on: brasilia::date_of(occurred_at),
            harvest_id,
        };
        Self::restore(
            Uuid::now_v7(),
            company_id,
            draft,
            None,
            CommercialStatus::Pending,
            0,
            Utc::now(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn restore(
        id: Uuid,
        company_id: Uuid,
        draft: WithdrawalDraft,
        charge: Option<WithdrawalCharge>,
        status: CommercialStatus,
        version: i64,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        positive("quantity", draft.quantity)?;
        Ok(Self {
            id,
            company_id,
            draft,
            charge,
            status,
            version,
            created_at,
        })
    }

    pub(crate) fn is_open(&self) -> bool {
        matches!(
            self.status,
            CommercialStatus::Pending | CommercialStatus::Priced
        )
    }

    pub(crate) fn charge_fee(&mut self, fee_per_sack: i64) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(withdrawal_not_open());
        }
        self.charge = Some(WithdrawalCharge::new(self.draft.quantity, fee_per_sack)?);
        self.status = CommercialStatus::Priced;
        Ok(())
    }

    pub(crate) fn cancel(&mut self) -> Result<(), DomainError> {
        if !self.is_open() {
            return Err(withdrawal_not_open());
        }
        self.status = CommercialStatus::Canceled;
        Ok(())
    }

    pub(crate) fn undo(&mut self, keeps_title: bool) -> bool {
        if !self.is_open() {
            return false;
        }
        self.status = if keeps_title {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
        true
    }

    pub(crate) fn value(&self) -> Option<i64> {
        self.charge.map(|charge| charge.value())
    }

    pub(crate) fn id(&self) -> Uuid {
        self.id
    }

    pub(crate) fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub(crate) fn movement_id(&self) -> Uuid {
        self.draft.movement_id
    }

    pub(crate) fn ticket_id(&self) -> Option<Uuid> {
        self.draft.ticket_id
    }

    pub(crate) fn producer_id(&self) -> Uuid {
        self.draft.producer_id
    }

    pub(crate) fn product_id(&self) -> Uuid {
        self.draft.product_id
    }

    pub(crate) fn quantity(&self) -> i64 {
        self.draft.quantity
    }

    pub(crate) fn withdrawn_on(&self) -> NaiveDate {
        self.draft.withdrawn_on
    }

    pub(crate) fn harvest_id(&self) -> Option<Uuid> {
        self.draft.harvest_id
    }

    pub(crate) fn charge(&self) -> Option<WithdrawalCharge> {
        self.charge
    }

    pub(crate) fn status(&self) -> CommercialStatus {
        self.status
    }

    #[cfg(test)]
    pub(crate) fn stored(&self) -> Self {
        Self {
            version: self.version + 1,
            ..self.clone()
        }
    }

    pub(crate) fn version(&self) -> i64 {
        self.version
    }

    pub(crate) fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn withdrawal(company_id: Uuid, quantity: i64) -> Withdrawal {
        Withdrawal::new(
            company_id,
            Uuid::now_v7(),
            None,
            Uuid::now_v7(),
            Uuid::now_v7(),
            quantity,
            Utc::now(),
            None,
        )
        .unwrap()
    }

    #[test]
    fn a_fee_values_it_per_sack() {
        let mut taken = withdrawal(Uuid::now_v7(), 18_000_000);
        assert_eq!(taken.status(), CommercialStatus::Pending);
        taken.charge_fee(250).unwrap();
        assert_eq!(taken.status(), CommercialStatus::Priced);
        assert_eq!(taken.value(), Some(75_000));
        taken.charge_fee(0).unwrap();
        assert_eq!(taken.value(), Some(0));
        assert!(taken.charge_fee(-1).is_err());
    }

    #[test]
    fn a_canceled_withdrawal_no_longer_changes() {
        let mut taken = withdrawal(Uuid::now_v7(), 1_000);
        taken.cancel().unwrap();
        assert!(matches!(
            taken.charge_fee(10),
            Err(DomainError::Rule {
                code: "withdrawal_not_open",
                ..
            })
        ));
        assert!(taken.cancel().is_err());
        assert!(!taken.undo(true));
    }
}
