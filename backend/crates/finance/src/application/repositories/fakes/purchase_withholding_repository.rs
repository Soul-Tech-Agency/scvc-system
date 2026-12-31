use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::{PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, paginate};
use crate::application::repositories::traits::purchase_withholding_repository::{
    PurchaseWithholdingFilter, PurchaseWithholdingRepository, WithheldEntry, WithheldPage,
    WithheldTotal,
};
use crate::enterprise::entities::purchase::Purchase;
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

#[async_trait]
impl PurchaseWithholdingRepository for FakeFinance {
    async fn list(
        &self,
        company_id: Uuid,
        filter: &PurchaseWithholdingFilter,
        page: &PageRequest,
    ) -> Result<WithheldPage, RepositoryError> {
        let state = self.state();
        let mut purchases: Vec<&Purchase> = state
            .purchases
            .iter()
            .filter(|purchase| {
                purchase.company_id() == company_id
                    && if filter.by_competence {
                        let month = purchase.competence().month();
                        filter
                            .period
                            .from()
                            .is_none_or(|from| month >= first_of_month(from))
                            && filter.period.to().is_none_or(|to| month <= to)
                    } else {
                        filter.period.contains(purchase.purchased_on())
                    }
                    && filter
                        .producer_id
                        .is_none_or(|id| purchase.producer_id() == id)
            })
            .collect();
        purchases.sort_by_key(|purchase| {
            std::cmp::Reverse((
                purchase.purchased_on(),
                purchase.created_at(),
                purchase.id(),
            ))
        });
        let mut entries = Vec::new();
        for purchase in purchases {
            let (Some(gross_value), Some(_)) = (purchase.value(), purchase.withheld_value()) else {
                continue;
            };
            for withholding in purchase.withholdings() {
                let Some(amount) = withholding.amount() else {
                    continue;
                };
                if withholding.status() == WithholdingStatus::Canceled
                    || filter.tax_id.is_some_and(|id| withholding.tax_id() != id)
                    || filter
                        .status
                        .is_some_and(|status| withholding.status() != status)
                {
                    continue;
                }
                let title = state
                    .monthly_withholdings
                    .iter()
                    .find(|month| {
                        month.company_id() == company_id
                            && month.tax_id() == withholding.tax_id()
                            && month.month() == purchase.competence().month()
                    })
                    .and_then(|month| {
                        state.titles.iter().find(|title| {
                            !title.is_removed()
                                && title.origin() == TitleOrigin::MonthlyWithholding(month.id())
                        })
                    });
                entries.push(WithheldEntry {
                    purchase_id: purchase.id(),
                    purchased_on: purchase.purchased_on(),
                    producer_id: purchase.producer_id(),
                    product_id: purchase.product_id(),
                    gross_value,
                    tax_id: withholding.tax_id(),
                    tax_name: withholding.name().to_string(),
                    rate: withholding.rate(),
                    amount,
                    status: withholding.status(),
                    title_id: title.map(|title| title.id()),
                    title_status: title.map(|title| title.status()),
                    competence: purchase.competence().month(),
                    competence_source: purchase.competence().source(),
                    competence_pending: purchase
                        .competence()
                        .pending()
                        .map(|pending| pending.month()),
                    competence_pending_reason: purchase
                        .competence()
                        .pending()
                        .map(|pending| pending.reason()),
                    due_on: title.and_then(|title| {
                        title
                            .next_due_on()
                            .or_else(|| title.installments().last().map(|last| last.due_on()))
                    }),
                });
            }
        }
        let mut sums: BTreeMap<Uuid, (i64, i64)> = BTreeMap::new();
        for entry in &entries {
            let sum = sums.entry(entry.tax_id).or_default();
            sum.0 += entry.amount;
            if entry.status == WithholdingStatus::Reverted {
                sum.1 += entry.amount;
            }
        }
        let mut totals: Vec<WithheldTotal> = sums
            .into_iter()
            .map(|(tax_id, (amount, reverted))| WithheldTotal {
                tax_id,
                name: state
                    .withholding_taxes
                    .iter()
                    .find(|tax| tax.id() == tax_id)
                    .map(|tax| tax.name().to_string())
                    .unwrap_or_default(),
                amount,
                reverted,
            })
            .collect();
        totals.sort_by(|a, b| (&a.name, a.tax_id).cmp(&(&b.name, b.tax_id)));
        let page = paginate(entries, page);
        Ok(WithheldPage {
            items: page.items,
            total: page.total,
            totals,
        })
    }
}
