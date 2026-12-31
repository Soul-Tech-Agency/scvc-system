use std::collections::BTreeMap;

use async_trait::async_trait;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::purchase_withholding_repository::{
    PurchaseWithholdingFilter, PurchaseWithholdingRepository, WaitingGuide, WaitingPurchase,
    WithheldEntry, WithheldPage, WithheldTotal,
};
use crate::enterprise::entities::purchase::{Purchase, PurchaseWithholding};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

struct Waiting<'a> {
    guide: &'a Title,
    purchase: &'a Purchase,
    withholding: &'a PurchaseWithholding,
}

fn noted(state: &State, purchase_id: Uuid) -> bool {
    state
        .competence_sources
        .get(&purchase_id)
        .is_some_and(|(fiscal, documents)| !fiscal.is_empty() || !documents.is_empty())
}

fn waiting(state: &State, company_id: Uuid) -> Vec<Waiting<'_>> {
    let guide = |tax_id: Uuid, purchase: &Purchase| {
        let month = state.monthly_withholdings.iter().find(|month| {
            month.company_id() == company_id
                && month.tax_id() == tax_id
                && month.month() == purchase.competence().month()
        })?;
        state.titles.iter().find(|title| {
            !title.is_removed()
                && !title.is_reversed()
                && title.origin() == TitleOrigin::MonthlyWithholding(month.id())
        })
    };
    let mut waiting: Vec<Waiting<'_>> = state
        .purchases
        .iter()
        .filter(|purchase| {
            purchase.company_id() == company_id
                && purchase.status() == CommercialStatus::Priced
                && !noted(state, purchase.id())
        })
        .flat_map(|purchase| {
            purchase
                .withholdings()
                .iter()
                .filter(|withholding| {
                    withholding.status() == WithholdingStatus::Withheld
                        && withholding.amount().is_some_and(|amount| amount > 0)
                })
                .filter_map(move |withholding| {
                    Some(Waiting {
                        guide: guide(withholding.tax_id(), purchase)?,
                        purchase,
                        withholding,
                    })
                })
        })
        .collect();
    waiting.sort_by_key(|row| {
        (
            row.purchase.purchased_on(),
            row.purchase.created_at(),
            row.purchase.id(),
        )
    });
    waiting
}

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

    async fn guides_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Option<Uuid>,
    ) -> Result<Vec<WaitingGuide>, RepositoryError> {
        let state = self.state();
        let mut guides: Vec<WaitingGuide> = Vec::new();
        for row in waiting(&state, company_id) {
            if title_id.is_some_and(|id| row.guide.id() != id) {
                continue;
            }
            let position = guides
                .iter()
                .position(|guide| guide.title_id == row.guide.id())
                .unwrap_or_else(|| {
                    guides.push(WaitingGuide {
                        title_id: row.guide.id(),
                        title_description: row.guide.description().to_string(),
                        month: row.purchase.competence().month(),
                        due_on: row
                            .guide
                            .next_due_on()
                            .or_else(|| row.guide.installments().last().map(|last| last.due_on()))
                            .unwrap(),
                        paid: row.guide.open_amount() == 0,
                        amount: 0,
                        purchase_ids: Vec::new(),
                    });
                    guides.len() - 1
                });
            guides[position].amount += row.withholding.amount().unwrap();
            guides[position].purchase_ids.push(row.purchase.id());
        }
        guides.sort_by(|a, b| {
            (a.due_on, &a.title_description, a.title_id).cmp(&(
                b.due_on,
                &b.title_description,
                b.title_id,
            ))
        });
        Ok(guides)
    }

    async fn has_note(&self, company_id: Uuid, purchase_id: Uuid) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state
            .purchases
            .iter()
            .any(|purchase| purchase.company_id() == company_id && purchase.id() == purchase_id)
            && noted(&state, purchase_id))
    }

    async fn purchases_waiting_for_note(
        &self,
        company_id: Uuid,
        title_id: Uuid,
        page: &PageRequest,
    ) -> Result<Page<WaitingPurchase>, RepositoryError> {
        let state = self.state();
        let purchases = waiting(&state, company_id)
            .into_iter()
            .filter(|row| row.guide.id() == title_id)
            .map(|row| WaitingPurchase {
                purchase_id: row.purchase.id(),
                producer_id: row.purchase.producer_id(),
                purchased_on: row.purchase.purchased_on(),
                product_id: row.purchase.product_id(),
                gross_value: row.purchase.value().unwrap(),
                tax_name: row.withholding.name().to_string(),
                rate: row.withholding.rate(),
                amount: row.withholding.amount().unwrap(),
                producer_note: row.purchase.producer_note(),
            })
            .collect();
        Ok(paginate(purchases, page))
    }
}
