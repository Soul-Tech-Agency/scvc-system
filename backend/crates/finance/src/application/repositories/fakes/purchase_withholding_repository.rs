use std::collections::BTreeMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::{FakeFinance, State, paginate};
use crate::application::repositories::traits::purchase_withholding_repository::{
    Guide, GuideFilter, PurchaseWithholdingFilter, PurchaseWithholdingRepository, WaitingGuide,
    WaitingPurchase, WithheldEntry, WithheldPage, WithheldTotal,
};
use crate::enterprise::entities::monthly_withholding::MonthlyWithholding;
use crate::enterprise::entities::purchase::{Purchase, PurchaseWithholding};
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::first_of_month;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::offset_purpose::OffsetPurpose;
use crate::enterprise::value_objects::title_origin::TitleOrigin;
use crate::enterprise::value_objects::withholding_status::WithholdingStatus;

struct Waiting<'a> {
    guide: &'a Title,
    purchase: &'a Purchase,
    withholding: &'a PurchaseWithholding,
    amount: i64,
}

fn noted(state: &State, purchase_id: Uuid) -> bool {
    state
        .competence_sources
        .get(&purchase_id)
        .is_some_and(|(fiscal, documents)| !fiscal.is_empty() || !documents.is_empty())
}

/// The guides of a month that aren't removed, the first to enter it first.
fn guides_of<'a>(state: &'a State, month: &MonthlyWithholding) -> Vec<&'a Title> {
    let mut guides: Vec<&Title> = state
        .titles
        .iter()
        .filter(|title| {
            !title.is_removed() && title.origin() == TitleOrigin::MonthlyWithholding(month.id())
        })
        .collect();
    guides.sort_by_key(|title| title.origin_seq());
    guides
}

/// The guide what a withheld amount has on one is on: the `named` one, or its month's first.
fn own_guide<'a>(
    state: &'a State,
    purchase: &Purchase,
    tax_id: Uuid,
    named: Option<Uuid>,
) -> Option<&'a Title> {
    let month = state.monthly_withholdings.iter().find(|month| {
        month.company_id() == purchase.company_id()
            && month.tax_id() == tax_id
            && month.month() == purchase.competence().month()
    })?;
    guides_of(state, month)
        .into_iter()
        .find(|title| named.is_none_or(|id| title.id() == id))
}

fn due_on(guide: &Title) -> NaiveDate {
    guide
        .next_due_on()
        .or_else(|| guide.installments().last().map(|last| last.due_on()))
        .unwrap()
}

fn reversed(state: &State, guide: &Title) -> i64 {
    state
        .settlements
        .iter()
        .filter(|settlement| {
            settlement.title_id() == guide.id()
                && !settlement.is_removed()
                && state.offsets.iter().any(|offset| {
                    Some(offset.id()) == settlement.offset_id()
                        && offset.purpose() == OffsetPurpose::Reversal
                        && !offset.is_removed()
                })
        })
        .map(|settlement| settlement.amount())
        .sum()
}

fn difference(state: &State, guide: &Title) -> i64 {
    state
        .purchases
        .iter()
        .filter(|purchase| purchase.company_id() == guide.company_id())
        .flat_map(|purchase| {
            purchase
                .withholdings()
                .iter()
                .map(move |own| (purchase, own))
        })
        .filter(|(_, own)| own.status() == WithholdingStatus::Reverted)
        .flat_map(|(purchase, own)| {
            own.by_guide()
                .into_iter()
                .map(move |(named, amount)| (purchase, own.tax_id(), named, amount))
        })
        .filter(|(purchase, tax_id, named, _)| {
            own_guide(state, purchase, *tax_id, *named)
                .is_some_and(|title| title.id() == guide.id())
        })
        .map(|(.., amount)| amount)
        .sum()
}

fn guides(state: &State, company_id: Uuid, filter: &GuideFilter) -> Vec<Guide> {
    let tax_name = |month: &MonthlyWithholding| {
        state
            .withholding_taxes
            .iter()
            .find(|tax| tax.id() == month.tax_id())
            .map(|tax| tax.name().to_string())
            .unwrap_or_default()
    };
    let mut months: Vec<&MonthlyWithholding> = state
        .monthly_withholdings
        .iter()
        .filter(|month| {
            month.company_id() == company_id
                && filter.tax_id.is_none_or(|id| month.tax_id() == id)
                && filter
                    .period
                    .from()
                    .is_none_or(|from| month.month() >= first_of_month(from))
                && filter.period.to().is_none_or(|to| month.month() <= to)
        })
        .collect();
    months.sort_by_key(|month| (month.month(), tax_name(month), month.tax_id()));
    months
        .into_iter()
        .flat_map(|month| {
            guides_of(state, month)
                .into_iter()
                .zip(1..)
                .map(move |(title, number)| (month, title, number))
        })
        .filter(|(_, title, _)| {
            filter
                .title_ids
                .as_ref()
                .is_none_or(|ids| ids.contains(&title.id()))
        })
        .map(|(month, title, number)| Guide {
            title_id: title.id(),
            description: title.description().to_string(),
            tax_name: tax_name(month),
            month: month.month(),
            number,
            due_on: due_on(title),
            amount: title.amount(),
            settled: title.settled(),
            reversed: reversed(state, title),
            difference: difference(state, title),
        })
        .collect()
}

fn waiting(state: &State, company_id: Uuid) -> Vec<Waiting<'_>> {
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
                .filter(|withholding| withholding.status() == WithholdingStatus::Withheld)
                .flat_map(|withholding| {
                    withholding
                        .by_guide()
                        .into_iter()
                        .map(move |(named, amount)| (withholding, named, amount))
                })
                .filter(|(.., amount)| *amount > 0)
                .filter_map(move |(withholding, named, amount)| {
                    Some(Waiting {
                        guide: own_guide(state, purchase, withholding.tax_id(), named)
                            .filter(|title| !title.is_reversed())?,
                        purchase,
                        withholding,
                        amount,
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
        let guides = guides(&state, company_id, &GuideFilter::default());
        let mut entries = Vec::new();
        for purchase in purchases {
            let (Some(gross_value), Some(_)) = (purchase.value(), purchase.withheld_value()) else {
                continue;
            };
            for withholding in purchase.withholdings() {
                if withholding.status() == WithholdingStatus::Canceled
                    || filter.tax_id.is_some_and(|id| withholding.tax_id() != id)
                    || filter
                        .status
                        .is_some_and(|status| withholding.status() != status)
                {
                    continue;
                }
                for (named, amount) in withholding.by_guide() {
                    let title_id = own_guide(&state, purchase, withholding.tax_id(), named)
                        .map(|title| title.id());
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
                        guide: guides
                            .iter()
                            .find(|guide| Some(guide.title_id) == title_id)
                            .cloned(),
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
                    });
                }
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

    async fn guides(
        &self,
        company_id: Uuid,
        filter: &GuideFilter,
    ) -> Result<Vec<Guide>, RepositoryError> {
        Ok(guides(&self.state(), company_id, filter))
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
                        due_on: due_on(row.guide),
                        paid: row.guide.open_amount() == 0,
                        amount: 0,
                        purchase_ids: Vec::new(),
                    });
                    guides.len() - 1
                });
            guides[position].amount += row.amount;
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
                amount: row.amount,
                producer_note: row.purchase.producer_note(),
            })
            .collect();
        Ok(paginate(purchases, page))
    }
}
