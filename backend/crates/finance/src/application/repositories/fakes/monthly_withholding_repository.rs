use std::collections::HashSet;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use super::FakeFinance;
use crate::application::repositories::traits::monthly_withholding_repository::MonthlyWithholdingRepository;
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;

#[async_trait]
impl MonthlyWithholdingRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
        month: NaiveDate,
    ) -> Result<Option<MonthlyWithholding>, RepositoryError> {
        Ok(self
            .state()
            .monthly_withholdings
            .iter()
            .find(|stored| {
                stored.company_id() == company_id
                    && stored.tax_id() == tax_id
                    && stored.month() == month
            })
            .copied())
    }

    async fn of_tax(
        &self,
        company_id: Uuid,
        tax_id: Uuid,
    ) -> Result<Vec<MonthlyWithholding>, RepositoryError> {
        let mut months: Vec<MonthlyWithholding> = self
            .state()
            .monthly_withholdings
            .iter()
            .filter(|stored| stored.company_id() == company_id && stored.tax_id() == tax_id)
            .copied()
            .collect();
        months.sort_by_key(|month| (month.month(), month.id()));
        Ok(months)
    }

    async fn titles_ever_settled(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<HashSet<Uuid>, RepositoryError> {
        let state = self.state();
        Ok(state
            .settlements
            .iter()
            .filter(|settlement| {
                settlement.company_id() == company_id && title_ids.contains(&settlement.title_id())
            })
            .filter(|settlement| {
                !state.offsets.iter().any(|offset| {
                    Some(offset.id()) == settlement.offset_id() && offset.is_reversal()
                })
            })
            .map(|settlement| settlement.title_id())
            .collect())
    }
}
