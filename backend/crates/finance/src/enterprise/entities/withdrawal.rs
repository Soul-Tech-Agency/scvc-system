use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::money::value_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WithdrawalCharge {
    fee_per_sack: i64,
    value: i64,
}

impl WithdrawalCharge {
    pub fn restore(fee_per_sack: i64, value: i64) -> Result<Self, DomainError> {
        if fee_per_sack < 0 || value < 0 {
            return Err(DomainError::Invalid {
                field: "fee_per_sack",
                message: "A taxa não pode ser negativa.".to_string(),
            });
        }
        Ok(Self {
            fee_per_sack,
            value,
        })
    }

    pub fn fee_per_sack(&self) -> i64 {
        self.fee_per_sack
    }

    pub fn value(&self) -> i64 {
        self.value
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PartnerContractLink {
    pub contract_id: Uuid,
    pub at: DateTime<Utc>,
    pub by: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withdrawal {
    id: Uuid,
    company_id: Uuid,
    movement_id: Uuid,
    ticket_id: Option<Uuid>,
    producer_id: Uuid,
    product_id: Uuid,
    quantity: i64,
    withdrawn_on: NaiveDate,
    harvest_id: Option<Uuid>,
    charge: Option<WithdrawalCharge>,
    status: CommercialStatus,
    partner_contract: Option<PartnerContractLink>,
    waived_by_service_contract_id: Option<Uuid>,
    version: i64,
    created_at: DateTime<Utc>,
}

pub struct WithdrawalDraft {
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub ticket_id: Option<Uuid>,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub occurred_at: DateTime<Utc>,
    pub harvest_id: Option<Uuid>,
}

pub struct WithdrawalRecord {
    pub id: Uuid,
    pub company_id: Uuid,
    pub movement_id: Uuid,
    pub ticket_id: Option<Uuid>,
    pub producer_id: Uuid,
    pub product_id: Uuid,
    pub quantity: i64,
    pub withdrawn_on: NaiveDate,
    pub harvest_id: Option<Uuid>,
    pub charge: Option<WithdrawalCharge>,
    pub status: CommercialStatus,
    pub partner_contract: Option<PartnerContractLink>,
    pub waived_by_service_contract_id: Option<Uuid>,
    pub version: i64,
    pub created_at: DateTime<Utc>,
}

fn check_quantity(quantity: i64) -> Result<(), DomainError> {
    if quantity <= 0 {
        return Err(DomainError::Invalid {
            field: "quantity",
            message: "A quantidade deve ser maior que zero.".to_string(),
        });
    }
    Ok(())
}

impl Withdrawal {
    pub fn new(draft: WithdrawalDraft) -> Result<Self, DomainError> {
        check_quantity(draft.quantity)?;
        Ok(Self {
            id: Uuid::now_v7(),
            company_id: draft.company_id,
            movement_id: draft.movement_id,
            ticket_id: draft.ticket_id,
            producer_id: draft.producer_id,
            product_id: draft.product_id,
            quantity: draft.quantity,
            withdrawn_on: date_of(draft.occurred_at),
            harvest_id: draft.harvest_id,
            charge: None,
            status: CommercialStatus::Pending,
            partner_contract: None,
            waived_by_service_contract_id: None,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: WithdrawalRecord) -> Result<Self, DomainError> {
        check_quantity(record.quantity)?;
        Ok(Self {
            id: record.id,
            company_id: record.company_id,
            movement_id: record.movement_id,
            ticket_id: record.ticket_id,
            producer_id: record.producer_id,
            product_id: record.product_id,
            quantity: record.quantity,
            withdrawn_on: record.withdrawn_on,
            harvest_id: record.harvest_id,
            charge: record.charge,
            status: record.status,
            partner_contract: record.partner_contract,
            waived_by_service_contract_id: record.waived_by_service_contract_id,
            version: record.version,
            created_at: record.created_at,
        })
    }

    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn company_id(&self) -> Uuid {
        self.company_id
    }

    pub fn movement_id(&self) -> Uuid {
        self.movement_id
    }

    pub fn ticket_id(&self) -> Option<Uuid> {
        self.ticket_id
    }

    pub fn producer_id(&self) -> Uuid {
        self.producer_id
    }

    pub fn product_id(&self) -> Uuid {
        self.product_id
    }

    pub fn quantity(&self) -> i64 {
        self.quantity
    }

    pub fn withdrawn_on(&self) -> NaiveDate {
        self.withdrawn_on
    }

    pub fn harvest_id(&self) -> Option<Uuid> {
        self.harvest_id
    }

    pub fn charge(&self) -> Option<WithdrawalCharge> {
        self.charge
    }

    pub fn status(&self) -> CommercialStatus {
        self.status
    }

    pub fn partner_contract(&self) -> Option<PartnerContractLink> {
        self.partner_contract
    }

    pub fn partner_contract_id(&self) -> Option<Uuid> {
        self.partner_contract.map(|link| link.contract_id)
    }

    pub fn waived_by_service_contract_id(&self) -> Option<Uuid> {
        self.waived_by_service_contract_id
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

    pub fn is_undone(&self) -> bool {
        matches!(
            self.status,
            CommercialStatus::Canceled | CommercialStatus::Reverted
        )
    }

    pub fn check_chargeable(&self) -> Result<(), DomainError> {
        if self.is_undone() {
            return Err(DomainError::Rule {
                code: "withdrawal_undone",
                message: "Esta retirada foi cancelada ou desfeita.".to_string(),
            });
        }
        Ok(())
    }

    pub fn charge_fee(&mut self, fee_per_sack: i64) -> Result<(), DomainError> {
        self.check_chargeable()?;
        if fee_per_sack < 0 {
            return Err(DomainError::Invalid {
                field: "fee_per_sack",
                message: "A taxa não pode ser negativa.".to_string(),
            });
        }
        self.charge = Some(WithdrawalCharge {
            fee_per_sack,
            value: value_of(self.quantity, fee_per_sack)?,
        });
        self.status = CommercialStatus::Priced;
        Ok(())
    }

    pub fn waive(&mut self, service_contract_id: Uuid) -> Result<(), DomainError> {
        self.charge_fee(0)?;
        self.waived_by_service_contract_id = Some(service_contract_id);
        Ok(())
    }

    pub fn link_to(&mut self, contract_id: Uuid, by: Uuid, at: DateTime<Utc>) {
        self.partner_contract = Some(PartnerContractLink {
            contract_id,
            at,
            by,
        });
    }

    pub fn unlink(&mut self) {
        self.partner_contract = None;
    }

    pub fn undo(&mut self, title_kept: bool) {
        self.status = if title_kept {
            CommercialStatus::Reverted
        } else {
            CommercialStatus::Canceled
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn withdrawal() -> Withdrawal {
        Withdrawal::new(WithdrawalDraft {
            company_id: Uuid::now_v7(),
            movement_id: Uuid::now_v7(),
            ticket_id: None,
            producer_id: Uuid::now_v7(),
            product_id: Uuid::now_v7(),
            quantity: 18_000_000,
            occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
            harvest_id: None,
        })
        .unwrap()
    }

    #[test]
    fn a_withdrawal_links_to_one_contract_and_unlinks() {
        let mut withdrawal = withdrawal();
        let (first, second, member) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        assert_eq!(withdrawal.partner_contract_id(), None);

        withdrawal.link_to(first, member, Utc::now());
        withdrawal.link_to(second, member, Utc::now());
        assert_eq!(withdrawal.partner_contract_id(), Some(second));

        withdrawal.unlink();
        assert_eq!(withdrawal.partner_contract(), None);
    }

    #[test]
    fn a_withdrawal_waits_for_a_fee() {
        let withdrawal = withdrawal();

        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
        assert_eq!(withdrawal.charge(), None);
    }

    #[test]
    fn the_fee_values_the_sacks_taken() {
        let mut withdrawal = withdrawal();
        withdrawal.charge_fee(350).unwrap();

        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.charge().unwrap().value(), 105_000);
        withdrawal.charge_fee(0).unwrap();
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert!(withdrawal.charge_fee(-1).is_err());
    }

    #[test]
    fn a_waived_withdrawal_is_priced_at_zero_and_names_the_service_contract() {
        let mut withdrawal = withdrawal();
        let contract = Uuid::now_v7();

        withdrawal.waive(contract).unwrap();

        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.waived_by_service_contract_id(), Some(contract));
        withdrawal.charge_fee(350).unwrap();
        assert_eq!(withdrawal.waived_by_service_contract_id(), Some(contract));
    }

    #[test]
    fn an_undone_withdrawal_is_not_charged() {
        let mut withdrawal = withdrawal();
        withdrawal.undo(false);

        assert_eq!(withdrawal.status(), CommercialStatus::Canceled);
        assert!(matches!(
            withdrawal.charge_fee(100),
            Err(DomainError::Rule {
                code: "withdrawal_undone",
                ..
            })
        ));
    }
}
