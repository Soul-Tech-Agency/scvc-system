use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::withdrawal_repository::{
    WithdrawalFilter, WithdrawalRepository,
};
use crate::enterprise::entities::withdrawal::Withdrawal;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;

#[async_trait]
impl WithdrawalRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        Ok(self
            .state()
            .withdrawals
            .iter()
            .find(|withdrawal| withdrawal.company_id() == company_id && withdrawal.id() == id)
            .cloned())
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<Withdrawal>, RepositoryError> {
        Ok(self
            .state()
            .withdrawals
            .iter()
            .find(|withdrawal| {
                withdrawal.company_id() == company_id && withdrawal.movement_id() == movement_id
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<Withdrawal>, RepositoryError> {
        let state = self.state();
        let shareholders: Vec<Uuid> = state
            .settings
            .iter()
            .find(|settings| settings.company_id() == company_id)
            .map(|settings| settings.shareholder_ids().to_vec())
            .unwrap_or_default();
        let mut withdrawals: Vec<Withdrawal> = state
            .withdrawals
            .iter()
            .filter(|withdrawal| withdrawal.company_id() == company_id)
            .filter(|withdrawal| {
                filter
                    .producer_id
                    .is_none_or(|id| withdrawal.producer_id() == id)
                    && filter
                        .product_id
                        .is_none_or(|id| withdrawal.product_id() == id)
                    && filter
                        .harvest_id
                        .is_none_or(|id| withdrawal.harvest_id() == Some(id))
                    && filter
                        .status
                        .is_none_or(|status| withdrawal.status() == status)
                    && filter.period.contains(withdrawal.withdrawn_on())
                    && filter
                        .ticket_id
                        .is_none_or(|id| withdrawal.ticket_id() == Some(id))
                    && filter
                        .movement_id
                        .is_none_or(|id| withdrawal.movement_id() == id)
                    && filter
                        .partner_contract_id
                        .is_none_or(|id| withdrawal.partner_contract_id() == Some(id))
                    && filter
                        .fee_exemption
                        .is_none_or(|exemption| withdrawal.fee_exemption() == Some(exemption))
                    && (!filter.shareholder_with_fee
                        || (!withdrawal.is_undone()
                            && shareholders.contains(&withdrawal.producer_id())
                            && withdrawal.charge().is_some_and(|charge| charge.value() > 0)))
            })
            .cloned()
            .collect();
        withdrawals.sort_by_key(|withdrawal| {
            std::cmp::Reverse((
                withdrawal.withdrawn_on(),
                withdrawal.created_at(),
                withdrawal.id(),
            ))
        });
        Ok(paginate(withdrawals, page))
    }

    async fn pending(&self, company_id: Uuid) -> Result<Vec<Withdrawal>, RepositoryError> {
        let mut withdrawals: Vec<Withdrawal> = self
            .state()
            .withdrawals
            .iter()
            .filter(|withdrawal| {
                withdrawal.company_id() == company_id
                    && withdrawal.status() == CommercialStatus::Pending
            })
            .cloned()
            .collect();
        withdrawals.sort_by_key(|withdrawal| {
            (
                withdrawal.withdrawn_on(),
                withdrawal.created_at(),
                withdrawal.id(),
            )
        });
        Ok(withdrawals)
    }
}
