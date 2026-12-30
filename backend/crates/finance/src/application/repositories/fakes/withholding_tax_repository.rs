use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::withholding_tax_repository::{
    MAX_NOTICES, ProducerTax, WithholdingTaxFilter, WithholdingTaxRepository,
};
use crate::enterprise::entities::withholding_notice::{WithholdingChange, WithholdingNotice};
use crate::enterprise::entities::withholding_tax::WithholdingTax;

fn by_name(taxes: &mut [WithholdingTax]) {
    taxes.sort_by(|a, b| (a.name(), a.id()).cmp(&(b.name(), b.id())));
}

#[async_trait]
impl WithholdingTaxRepository for FakeFinance {
    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<WithholdingTax>, RepositoryError> {
        Ok(self
            .state()
            .withholding_taxes
            .iter()
            .find(|tax| tax.company_id() == company_id && tax.id() == id && !tax.is_removed())
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<WithholdingTax>, RepositoryError> {
        Ok(self
            .state()
            .withholding_taxes
            .iter()
            .filter(|tax| tax.company_id() == company_id && ids.contains(&tax.id()))
            .cloned()
            .collect())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &WithholdingTaxFilter,
        page: &PageRequest,
    ) -> Result<Page<WithholdingTax>, RepositoryError> {
        let mut taxes: Vec<WithholdingTax> = self
            .state()
            .withholding_taxes
            .iter()
            .filter(|tax| tax.company_id() == company_id && !tax.is_removed())
            .filter(|tax| filter.active.is_none_or(|active| tax.is_active() == active))
            .cloned()
            .collect();
        by_name(&mut taxes);
        Ok(paginate(taxes, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().withholding_taxes.iter().any(|tax| {
            tax.company_id() == company_id
                && !tax.is_removed()
                && tax.name() == name
                && Some(tax.id()) != except
        }))
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.state().purchases.iter().any(|purchase| {
            purchase.company_id() == company_id
                && purchase
                    .withholdings()
                    .iter()
                    .any(|withholding| withholding.tax_id() == id)
        }))
    }

    async fn of_producer(
        &self,
        company_id: Uuid,
        producer_id: Uuid,
    ) -> Result<Vec<ProducerTax>, RepositoryError> {
        let state = self.state();
        let mut taxes: Vec<WithholdingTax> = state
            .withholding_taxes
            .iter()
            .filter(|tax| tax.company_id() == company_id && !tax.is_removed())
            .cloned()
            .collect();
        by_name(&mut taxes);
        Ok(taxes
            .into_iter()
            .map(|tax| {
                let setting = state
                    .producer_withholdings
                    .iter()
                    .find(|setting| {
                        setting.company_id() == company_id
                            && setting.producer_id() == producer_id
                            && setting.tax_id() == tax.id()
                    })
                    .map(|setting| setting.withheld());
                ProducerTax { tax, setting }
            })
            .collect())
    }

    async fn notices(
        &self,
        company_id: Uuid,
        since: DateTime<Utc>,
        only_moves: bool,
    ) -> Result<Vec<WithholdingNotice>, RepositoryError> {
        let mut notices: Vec<WithholdingNotice> = self
            .state()
            .withholding_notices
            .iter()
            .filter(|notice| notice.company_id == company_id && notice.created_at >= since)
            .filter(|notice| {
                !only_moves || matches!(notice.change, WithholdingChange::MonthMoved { .. })
            })
            .cloned()
            .collect();
        notices.sort_by_key(|notice| std::cmp::Reverse((notice.created_at, notice.id)));
        notices.truncate(MAX_NOTICES);
        Ok(notices)
    }
}
