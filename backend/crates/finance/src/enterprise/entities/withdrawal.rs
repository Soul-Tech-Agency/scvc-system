use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::DomainError;
use uuid::Uuid;

use crate::enterprise::value_objects::allocation::{
    Allocation, AllocationChange, AllocationLine, AllocationSource, Allocations,
};
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::fee_exemption::FeeExemption;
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
pub struct WaiverShares;

impl AllocationSource for WaiverShares {
    const MAX_ALLOCATIONS: usize = i16::MAX as usize;
    const EXCEEDS_CODE: &'static str = "allocation_exceeds_withdrawal";
    const EXCEEDS_MESSAGE: &'static str = "A soma das isenções passa da quantidade da retirada.";
}

pub type WithdrawalWaiverAllocation = Allocation;
pub type WithdrawalWaiverAllocations = Allocations<WaiverShares>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaiverBalance {
    pub service_contract_id: Uuid,
    pub remaining: i64,
}

pub fn waiver_lines(balances: &[WaiverBalance], quantity: i64) -> Vec<AllocationLine> {
    let mut left = quantity;
    let mut lines = Vec::new();
    for balance in balances {
        if left <= 0 {
            break;
        }
        if balance.remaining <= 0 {
            continue;
        }
        let share = balance.remaining.min(left);
        lines.push(AllocationLine {
            target_id: balance.service_contract_id,
            quantity: share,
        });
        left -= share;
    }
    lines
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
    waiver: WithdrawalWaiverAllocations,
    fee_exemption: Option<FeeExemption>,
    /// EST-18: the grams that were his; the rest he has to buy, and it pays no fee. `None` (stored
    /// before the field, or an event without it) means the whole quantity.
    covered_quantity: Option<i64>,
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
    pub waiver_allocations: Vec<WithdrawalWaiverAllocation>,
    pub waived_quantity: i64,
    pub waived_by_service_contract_id: Option<Uuid>,
    pub fee_exemption: Option<FeeExemption>,
    pub covered_quantity: Option<i64>,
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
            waiver: WithdrawalWaiverAllocations::empty(),
            fee_exemption: None,
            covered_quantity: None,
            version: 0,
            created_at: Utc::now(),
        })
    }

    pub fn restore(record: WithdrawalRecord) -> Result<Self, DomainError> {
        check_quantity(record.quantity)?;
        let covered = record.covered_quantity.unwrap_or(record.quantity);
        if !(0..=record.quantity).contains(&covered) {
            return Err(DomainError::Invalid {
                field: "covered_quantity",
                message: "A quantidade coberta gravada não bate com a retirada.".to_string(),
            });
        }
        let waiver = WithdrawalWaiverAllocations::restore(record.waiver_allocations, covered)?;
        let first = waiver.active().first().map(Allocation::target_id);
        let waived: i64 = waiver.active().iter().map(Allocation::quantity).sum();
        if waived != record.waived_quantity || first != record.waived_by_service_contract_id {
            return Err(DomainError::Invalid {
                field: "waived_quantity",
                message: "As isenções gravadas não batem com a retirada.".to_string(),
            });
        }
        if record.fee_exemption.is_some() && waived != 0 {
            return Err(DomainError::Invalid {
                field: "fee_exemption",
                message: "Uma retirada de sócio não tem isenção de contrato de serviço."
                    .to_string(),
            });
        }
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
            waiver,
            fee_exemption: record.fee_exemption,
            covered_quantity: record.covered_quantity,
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
        self.waiver.active().first().map(Allocation::target_id)
    }

    pub fn waiver(&self) -> &WithdrawalWaiverAllocations {
        &self.waiver
    }

    pub fn fee_exemption(&self) -> Option<FeeExemption> {
        self.fee_exemption
    }

    pub fn waived_quantity(&self) -> i64 {
        self.waiver.active().iter().map(Allocation::quantity).sum()
    }

    pub fn cover(&mut self, covered: Option<i64>) {
        self.covered_quantity = covered.map(|covered| covered.clamp(0, self.quantity));
    }

    pub fn covered_quantity(&self) -> Option<i64> {
        self.covered_quantity
    }

    fn covered(&self) -> i64 {
        self.covered_quantity.unwrap_or(self.quantity)
    }

    pub fn uncovered_quantity(&self) -> i64 {
        self.quantity - self.covered()
    }

    pub fn charged_quantity(&self) -> i64 {
        self.covered() - self.waived_quantity()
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
        let fee_per_sack = if self.charged_quantity() == 0 {
            0
        } else {
            fee_per_sack
        };
        self.charge = Some(WithdrawalCharge {
            fee_per_sack,
            value: value_of(self.charged_quantity(), fee_per_sack)?,
        });
        self.status = CommercialStatus::Priced;
        Ok(())
    }

    /// ADR 0055: a load taken from several harvests is one withdrawal per harvest, and their fees
    /// add up to the fee of a single one. `others` may have withdrawals of other loads.
    pub fn charge_load_fee(
        &mut self,
        fee_per_sack: i64,
        others: &[Withdrawal],
    ) -> Result<(), DomainError> {
        self.charge_fee(fee_per_sack)?;
        let (mut quantity, mut value) = (self.charged_quantity(), 0);
        let mut single = true;
        for other in others.iter().filter(|other| self.shares_load_with(other)) {
            let Some(charge) = other
                .charge
                .filter(|charge| charge.fee_per_sack == fee_per_sack)
            else {
                continue;
            };
            single = false;
            quantity += other.charged_quantity();
            value += charge.value;
        }
        if !single {
            self.charge = Some(WithdrawalCharge {
                fee_per_sack,
                value: (value_of(quantity, fee_per_sack)? - value).max(0),
            });
        }
        Ok(())
    }

    fn shares_load_with(&self, other: &Withdrawal) -> bool {
        self.ticket_id.is_some()
            && other.ticket_id == self.ticket_id
            && other.id != self.id
            && other.company_id == self.company_id
            && other.producer_id == self.producer_id
            && other.product_id == self.product_id
            && self.charged_quantity() > 0
            && !other.is_undone()
    }

    fn check_exemption_unwritten(&self) -> Result<(), DomainError> {
        self.check_chargeable()?;
        if !self.waiver.active().is_empty() || self.charge.is_some() || self.fee_exemption.is_some()
        {
            return Err(DomainError::Rule {
                code: "withdrawal_waiver_written",
                message: "A isenção da retirada já foi gravada.".to_string(),
            });
        }
        Ok(())
    }

    pub fn exempt_as_shareholder(&mut self) -> Result<(), DomainError> {
        self.check_exemption_unwritten()?;
        self.fee_exemption = Some(FeeExemption::Shareholder);
        self.charge_fee(0)
    }

    pub fn waive(&mut self, balances: &[WaiverBalance]) -> Result<(), DomainError> {
        self.check_exemption_unwritten()?;
        let lines = waiver_lines(balances, self.covered());
        if !lines.is_empty() {
            self.waiver
                .replace(&lines, self.covered(), AllocationChange::replaced(None))?;
        }
        if self.charged_quantity() == 0 {
            self.charge_fee(0)?;
        }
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
    fn the_fees_of_one_load_add_up_to_the_fee_of_a_single_withdrawal() {
        let of_load = |ticket_id, like: &Withdrawal| {
            Withdrawal::new(WithdrawalDraft {
                company_id: like.company_id(),
                movement_id: Uuid::now_v7(),
                ticket_id,
                producer_id: like.producer_id(),
                product_id: like.product_id(),
                quantity: 30_300,
                occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
                harvest_id: None,
            })
            .unwrap()
        };
        let value = |withdrawal: &Withdrawal| withdrawal.charge().unwrap().value();
        let ticket = Some(Uuid::now_v7());
        let like = withdrawal();
        let mut first = of_load(ticket, &like);
        let mut second = of_load(ticket, &like);
        let mut elsewhere = of_load(Some(Uuid::now_v7()), &like);
        let mut without_ticket = of_load(None, &like);

        first.charge_load_fee(100, &[]).unwrap();
        let others = [first.clone()];
        second.charge_load_fee(100, &others).unwrap();
        elsewhere.charge_load_fee(100, &others).unwrap();
        without_ticket
            .charge_load_fee(100, &[of_load(None, &like)])
            .unwrap();

        assert_eq!((value(&first), value(&second)), (51, 50));
        assert_eq!((value(&elsewhere), value(&without_ticket)), (51, 51));

        second.charge_load_fee(200, &others).unwrap();
        assert_eq!(value(&second), 101);
        second.charge_load_fee(0, &others).unwrap();
        assert_eq!(value(&second), 0);

        first.undo(false);
        second.charge_load_fee(100, &[first]).unwrap();
        assert_eq!(value(&second), 51);
    }

    const SACK: i64 = 60_000;

    fn balance(remaining_sacks: i64) -> WaiverBalance {
        WaiverBalance {
            service_contract_id: Uuid::now_v7(),
            remaining: remaining_sacks * SACK,
        }
    }

    #[test]
    fn a_withdrawal_inside_the_remaining_is_priced_at_zero_with_one_allocation() {
        let mut withdrawal = withdrawal();
        let contract = balance(400);

        withdrawal.waive(&[contract]).unwrap();

        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.waived_quantity(), 18_000_000);
        assert_eq!(withdrawal.charged_quantity(), 0);
        let shares = withdrawal.waiver().active();
        assert_eq!(shares.len(), 1);
        assert_eq!(shares[0].position(), 1);
        assert_eq!(shares[0].created_by(), None);
        assert_eq!(
            withdrawal.waived_by_service_contract_id(),
            Some(contract.service_contract_id)
        );
    }

    #[test]
    fn the_excess_over_the_remaining_pays_the_fee() {
        let mut withdrawal = withdrawal();

        withdrawal.waive(&[balance(100)]).unwrap();

        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
        assert_eq!(withdrawal.waived_quantity(), 100 * SACK);
        assert_eq!(withdrawal.charged_quantity(), 200 * SACK);
        withdrawal.charge_fee(200).unwrap();
        assert_eq!(withdrawal.charge().unwrap().value(), 40_000);
    }

    #[test]
    fn the_waiver_spills_over_to_the_next_contract_in_fifo_order() {
        let (older, empty, newer) = (balance(40), balance(-5), balance(100));
        let lines = waiver_lines(&[older, empty, newer], 70 * SACK);

        assert_eq!(
            lines,
            vec![
                AllocationLine {
                    target_id: older.service_contract_id,
                    quantity: 40 * SACK,
                },
                AllocationLine {
                    target_id: newer.service_contract_id,
                    quantity: 30 * SACK,
                },
            ]
        );
        let lines = waiver_lines(&[older, empty, newer], 160 * SACK);
        assert_eq!(
            lines.iter().map(|line| line.quantity).sum::<i64>(),
            140 * SACK
        );
    }

    #[test]
    fn spill_over_waives_the_whole_withdrawal_naming_the_first_contract() {
        let mut withdrawal = withdrawal();
        let (older, newer) = (balance(40), balance(400));

        withdrawal.waive(&[older, newer]).unwrap();

        let shares = withdrawal.waiver().active();
        assert_eq!(shares.len(), 2);
        assert_eq!(
            (
                shares[0].target_id(),
                shares[0].quantity(),
                shares[0].position()
            ),
            (older.service_contract_id, 40 * SACK, 1)
        );
        assert_eq!(
            (
                shares[1].target_id(),
                shares[1].quantity(),
                shares[1].position()
            ),
            (newer.service_contract_id, 260 * SACK, 2)
        );
        assert_eq!(withdrawal.charged_quantity(), 0);
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(
            withdrawal.waived_by_service_contract_id(),
            Some(older.service_contract_id)
        );
    }

    #[test]
    fn no_remaining_leaves_the_withdrawal_without_allocations() {
        let mut withdrawal = withdrawal();

        withdrawal.waive(&[balance(0), balance(-3)]).unwrap();

        assert!(withdrawal.waiver().active().is_empty());
        assert_eq!(withdrawal.waived_by_service_contract_id(), None);
        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
    }

    #[test]
    fn a_fully_waived_withdrawal_stays_at_zero_after_a_fee_update() {
        let mut withdrawal = withdrawal();
        withdrawal.waive(&[balance(300)]).unwrap();

        withdrawal.charge_fee(350).unwrap();

        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
        assert_eq!(withdrawal.waived_quantity(), 18_000_000);
    }

    #[test]
    fn a_partly_waived_withdrawal_takes_the_fee_on_its_charged_part() {
        let mut withdrawal = withdrawal();
        withdrawal.waive(&[balance(100)]).unwrap();

        withdrawal.charge_fee(350).unwrap();

        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 350);
        assert_eq!(withdrawal.charge().unwrap().value(), 200 * 350);
    }

    #[test]
    fn the_waiver_is_written_only_once() {
        let mut withdrawal = withdrawal();
        withdrawal.waive(&[balance(10)]).unwrap();

        assert!(matches!(
            withdrawal.waive(&[balance(10)]),
            Err(DomainError::Rule {
                code: "withdrawal_waiver_written",
                ..
            })
        ));
    }

    fn record_of(withdrawal: &Withdrawal) -> WithdrawalRecord {
        WithdrawalRecord {
            id: withdrawal.id(),
            company_id: withdrawal.company_id(),
            movement_id: withdrawal.movement_id(),
            ticket_id: None,
            producer_id: withdrawal.producer_id(),
            product_id: withdrawal.product_id(),
            quantity: withdrawal.quantity(),
            withdrawn_on: withdrawal.withdrawn_on(),
            harvest_id: None,
            charge: withdrawal.charge(),
            status: withdrawal.status(),
            partner_contract: None,
            waiver_allocations: withdrawal.waiver().active().to_vec(),
            waived_quantity: withdrawal.waived_quantity(),
            waived_by_service_contract_id: withdrawal.waived_by_service_contract_id(),
            fee_exemption: withdrawal.fee_exemption(),
            covered_quantity: withdrawal.covered_quantity(),
            version: 0,
            created_at: withdrawal.created_at(),
        }
    }

    fn covering(sacks: i64) -> Withdrawal {
        let mut withdrawal = withdrawal();
        withdrawal.cover(Some(sacks * SACK));
        withdrawal
    }

    #[test]
    fn the_fee_is_charged_only_on_the_grain_that_was_the_producers() {
        let mut withdrawal = covering(240);

        withdrawal.waive(&[]).unwrap();
        assert_eq!(withdrawal.status(), CommercialStatus::Pending);
        withdrawal.charge_fee(200).unwrap();

        assert_eq!(withdrawal.quantity(), 300 * SACK);
        assert_eq!(withdrawal.charged_quantity(), 240 * SACK);
        assert_eq!(withdrawal.uncovered_quantity(), 60 * SACK);
        assert_eq!(withdrawal.charge().unwrap().value(), 240 * 200);
        withdrawal.charge_fee(350).unwrap();
        assert_eq!(withdrawal.charge().unwrap().value(), 240 * 350);
    }

    #[test]
    fn grain_that_was_never_his_pays_no_fee_and_never_waits_for_one() {
        let mut withdrawal = covering(0);

        withdrawal.waive(&[balance(400)]).unwrap();

        assert!(withdrawal.waiver().active().is_empty());
        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.uncovered_quantity(), withdrawal.quantity());
        withdrawal.charge_load_fee(200, &[]).unwrap();
        let charge = withdrawal.charge().unwrap();
        assert_eq!((charge.fee_per_sack(), charge.value()), (0, 0));
    }

    #[test]
    fn a_withdrawal_without_the_covered_quantity_was_all_his() {
        let mut withdrawal = withdrawal();
        withdrawal.cover(None);

        assert_eq!(withdrawal.covered_quantity(), None);
        assert_eq!(withdrawal.uncovered_quantity(), 0);
        assert_eq!(withdrawal.charged_quantity(), withdrawal.quantity());
    }

    #[test]
    fn the_covered_quantity_never_leaves_the_withdrawal() {
        let mut withdrawal = withdrawal();

        withdrawal.cover(Some(-1));
        assert_eq!(withdrawal.covered_quantity(), Some(0));
        withdrawal.cover(Some(withdrawal.quantity() + 1));
        assert_eq!(withdrawal.covered_quantity(), Some(withdrawal.quantity()));
    }

    #[test]
    fn the_waiver_takes_only_the_covered_sacks() {
        let contract = balance(250);
        let mut waived = covering(240);
        waived.waive(&[contract]).unwrap();
        assert_eq!(waived.waived_quantity(), 240 * SACK);
        assert_eq!(waived.charged_quantity(), 0);
        assert_eq!(waived.uncovered_quantity(), 60 * SACK);
        assert_eq!(waived.status(), CommercialStatus::Priced);

        let mut partly = covering(240);
        partly.waive(&[balance(100)]).unwrap();
        partly.charge_fee(200).unwrap();
        assert_eq!(partly.waived_quantity(), 100 * SACK);
        assert_eq!(partly.charge().unwrap().value(), 140 * 200);
    }

    #[test]
    fn a_load_of_several_harvests_is_charged_once_on_its_covered_parts() {
        let ticket = Some(Uuid::now_v7());
        let like = withdrawal();
        let part = |quantity: i64, covered: i64| {
            let mut part = Withdrawal::new(WithdrawalDraft {
                company_id: like.company_id(),
                movement_id: Uuid::now_v7(),
                ticket_id: ticket,
                producer_id: like.producer_id(),
                product_id: like.product_id(),
                quantity,
                occurred_at: "2026-03-10T15:00:00Z".parse().unwrap(),
                harvest_id: None,
            })
            .unwrap();
            part.cover(Some(covered));
            part
        };
        let value = |withdrawal: &Withdrawal| withdrawal.charge().unwrap().value();
        let mut first = part(30_300, 30_300);
        let mut last = part(60_600, 30_300);
        let mut beyond = part(30_300, 0);

        first.charge_load_fee(100, &[]).unwrap();
        last.charge_load_fee(100, &[first.clone()]).unwrap();
        beyond
            .charge_load_fee(100, &[first.clone(), last.clone()])
            .unwrap();
        assert_eq!((value(&first), value(&last), value(&beyond)), (51, 50, 0));

        first
            .charge_load_fee(100, &[last.clone(), beyond.clone()])
            .unwrap();
        assert_eq!(value(&first) + value(&last), 101);
    }

    #[test]
    fn a_fee_typed_on_a_shareholder_withdrawal_leaves_out_the_grain_he_did_not_have() {
        let mut withdrawal = covering(240);
        withdrawal.exempt_as_shareholder().unwrap();
        assert_eq!(withdrawal.charge().unwrap().value(), 0);

        withdrawal.charge_fee(150).unwrap();

        assert_eq!(withdrawal.charge().unwrap().value(), 240 * 150);
    }

    #[test]
    fn restore_keeps_the_covered_quantity_and_refuses_one_that_does_not_fit() {
        let mut withdrawal = covering(240);
        withdrawal.waive(&[balance(100)]).unwrap();
        let restored = Withdrawal::restore(record_of(&withdrawal)).unwrap();
        assert_eq!(restored.covered_quantity(), Some(240 * SACK));
        assert_eq!(restored.charged_quantity(), 140 * SACK);

        for wrong in [-1, 300 * SACK + 1, 99 * SACK] {
            let mut record = record_of(&withdrawal);
            record.covered_quantity = Some(wrong);
            assert!(Withdrawal::restore(record).is_err(), "{wrong}");
        }
    }

    #[test]
    fn restore_refuses_mirrors_that_do_not_match_the_allocations() {
        let mut withdrawal = withdrawal();
        withdrawal.waive(&[balance(40), balance(400)]).unwrap();
        let restored = Withdrawal::restore(record_of(&withdrawal)).unwrap();
        assert_eq!(restored.waiver().active(), withdrawal.waiver().active());

        let mut wrong_sum = record_of(&withdrawal);
        wrong_sum.waived_quantity -= 1;
        assert!(Withdrawal::restore(wrong_sum).is_err());
        let mut wrong_first = record_of(&withdrawal);
        wrong_first.waived_by_service_contract_id = Some(Uuid::now_v7());
        assert!(Withdrawal::restore(wrong_first).is_err());
        let mut no_shares = record_of(&withdrawal);
        no_shares.waiver_allocations.clear();
        assert!(Withdrawal::restore(no_shares).is_err());
    }

    #[test]
    fn a_shareholder_withdrawal_is_priced_at_zero_with_the_mark() {
        let mut withdrawal = withdrawal();

        withdrawal.exempt_as_shareholder().unwrap();

        assert_eq!(withdrawal.status(), CommercialStatus::Priced);
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 0);
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
        assert_eq!(withdrawal.waived_quantity(), 0);
        assert_eq!(withdrawal.waived_by_service_contract_id(), None);
    }

    #[test]
    fn the_shareholder_exemption_refuses_an_undone_a_charged_or_a_waived_withdrawal() {
        let mut undone = withdrawal();
        undone.undo(true);
        assert!(matches!(
            undone.exempt_as_shareholder(),
            Err(DomainError::Rule {
                code: "withdrawal_undone",
                ..
            })
        ));

        let mut charged = withdrawal();
        charged.charge_fee(150).unwrap();
        let mut waived = withdrawal();
        waived.waive(&[balance(10)]).unwrap();
        let mut exempt = withdrawal();
        exempt.exempt_as_shareholder().unwrap();
        for mut written in [charged, waived, exempt] {
            assert!(matches!(
                written.exempt_as_shareholder(),
                Err(DomainError::Rule {
                    code: "withdrawal_waiver_written",
                    ..
                })
            ));
        }
    }

    #[test]
    fn a_shareholder_withdrawal_takes_no_service_contract_waiver() {
        let mut withdrawal = withdrawal();
        withdrawal.exempt_as_shareholder().unwrap();

        assert!(matches!(
            withdrawal.waive(&[balance(400)]),
            Err(DomainError::Rule {
                code: "withdrawal_waiver_written",
                ..
            })
        ));
        assert!(withdrawal.waiver().active().is_empty());
    }

    #[test]
    fn a_fee_typed_on_a_shareholder_withdrawal_values_it_all_and_keeps_the_mark() {
        let mut withdrawal = withdrawal();
        withdrawal.exempt_as_shareholder().unwrap();

        withdrawal.charge_fee(150).unwrap();
        assert_eq!(withdrawal.charge().unwrap().fee_per_sack(), 150);
        assert_eq!(withdrawal.charge().unwrap().value(), 300 * 150);
        assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));

        withdrawal.charge_fee(0).unwrap();
        assert_eq!(withdrawal.charge().unwrap().value(), 0);
        assert_eq!(withdrawal.fee_exemption(), Some(FeeExemption::Shareholder));
    }

    #[test]
    fn restore_keeps_the_mark_and_refuses_it_beside_a_waiver() {
        let mut exempt = withdrawal();
        exempt.exempt_as_shareholder().unwrap();
        let restored = Withdrawal::restore(record_of(&exempt)).unwrap();
        assert_eq!(restored.fee_exemption(), Some(FeeExemption::Shareholder));

        let mut waived = withdrawal();
        waived.waive(&[balance(10)]).unwrap();
        let mut both = record_of(&waived);
        both.fee_exemption = Some(FeeExemption::Shareholder);
        assert!(Withdrawal::restore(both).is_err());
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
