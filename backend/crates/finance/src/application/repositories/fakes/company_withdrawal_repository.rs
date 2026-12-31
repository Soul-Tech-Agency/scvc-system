use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::company_withdrawal_repository::{
    CompanyWithdrawalFilter, CompanyWithdrawalGroup, CompanyWithdrawalRepository,
};
use crate::enterprise::entities::company_withdrawal::CompanyWithdrawal;
use crate::enterprise::value_objects::harvest_position::Traded;
use crate::enterprise::value_objects::money::value_of;

fn filtered(
    state: &State,
    company_id: Uuid,
    filter: &CompanyWithdrawalFilter,
) -> Vec<CompanyWithdrawal> {
    state
        .company_withdrawals
        .iter()
        .filter(|row| {
            row.company_id == company_id
                && filter.product_id.is_none_or(|id| row.product_id == id)
                && filter
                    .harvest_id
                    .is_none_or(|id| row.harvest_id == Some(id))
                && filter.status.is_none_or(|status| row.status == status)
                && filter.period.contains(row.withdrawn_on)
                && filter.ticket_id.is_none_or(|id| row.ticket_id == Some(id))
                && filter.movement_id.is_none_or(|id| row.movement_id == id)
        })
        .cloned()
        .collect()
}

fn average_price(
    state: &State,
    company_id: Uuid,
    product_id: Uuid,
    harvest_id: Option<Uuid>,
) -> Option<i64> {
    let mut bought = Traded::default();
    for purchase in state.purchases.iter().filter(|purchase| {
        purchase.company_id() == company_id
            && purchase.product_id() == product_id
            && purchase.harvest_id() == harvest_id
            && !purchase.is_undone()
    }) {
        let item = purchase.item();
        bought.add(item.quantity(), item.value()).unwrap();
    }
    bought.average_price()
}

#[async_trait]
impl CompanyWithdrawalRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError> {
        Ok(self
            .state()
            .company_withdrawals
            .iter()
            .find(|row| row.company_id == company_id && row.id == id)
            .cloned())
    }

    async fn by_movement(
        &self,
        company_id: Uuid,
        movement_id: Uuid,
    ) -> Result<Option<CompanyWithdrawal>, RepositoryError> {
        Ok(self
            .state()
            .company_withdrawals
            .iter()
            .find(|row| row.company_id == company_id && row.movement_id == movement_id)
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
        page: &PageRequest,
    ) -> Result<Page<CompanyWithdrawal>, RepositoryError> {
        let mut rows = filtered(&self.state(), company_id, filter);
        rows.sort_by_key(|row| std::cmp::Reverse((row.withdrawn_on, row.created_at, row.id)));
        Ok(paginate(rows, page))
    }

    async fn groups(
        &self,
        company_id: Uuid,
        filter: &CompanyWithdrawalFilter,
    ) -> Result<Vec<CompanyWithdrawalGroup>, RepositoryError> {
        let state = self.state();
        let mut groups: Vec<CompanyWithdrawalGroup> = Vec::new();
        for row in filtered(&state, company_id, filter) {
            let at = groups.iter().position(|group| {
                (group.product_id, group.harvest_id) == (row.product_id, row.harvest_id)
            });
            let at = at.unwrap_or_else(|| {
                groups.push(CompanyWithdrawalGroup {
                    product_id: row.product_id,
                    harvest_id: row.harvest_id,
                    average_price: average_price(
                        &state,
                        company_id,
                        row.product_id,
                        row.harvest_id,
                    ),
                    quantity: 0,
                    cost: None,
                });
                groups.len() - 1
            });
            if filter.status.is_some() || !row.status.is_ended() {
                let group = &mut groups[at];
                group.quantity += row.quantity;
                if let Some(price) = group.average_price {
                    let cost = value_of(row.quantity, price).unwrap();
                    group.cost = Some(group.cost.unwrap_or(0) + cost);
                }
            }
        }
        groups.sort_by_key(|group| {
            (
                group.product_id,
                group.harvest_id.is_none(),
                group.harvest_id,
            )
        });
        Ok(groups)
    }
}
