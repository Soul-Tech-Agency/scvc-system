use std::collections::HashMap;

use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use super::shareholder_repository::is_payroll;
use super::{FakeFinance, paginate};
use crate::application::repositories::traits::category_repository::{
    CategoryRepository, CategoryTotals,
};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

#[async_trait]
impl CategoryRepository for FakeFinance {
    async fn ensure_defaults(
        &self,
        company_id: Uuid,
        defaults: &[Category],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut state = self.state();
        if state
            .categories
            .iter()
            .any(|category| category.company_id() == company_id)
        {
            return Ok(());
        }
        state.categories.extend(defaults.iter().cloned());
        state.actions.push(action.clone());
        Ok(())
    }

    async fn ensure_system(
        &self,
        category: &Category,
        action: &ActionPerformed,
    ) -> Result<Category, RepositoryError> {
        let mut state = self.state();
        if let Some(stored) = state.categories.iter().find(|stored| {
            stored.company_id() == category.company_id()
                && stored.system_key().is_some()
                && stored.system_key() == category.system_key()
        }) {
            return Ok(stored.clone());
        }
        state.categories.push(category.clone());
        state.actions.push(action.clone());
        Ok(category.clone())
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .find(|category| {
                category.company_id() == company_id && category.id() == id && !category.is_removed()
            })
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .filter(|category| category.company_id() == company_id && ids.contains(&category.id()))
            .cloned()
            .collect())
    }

    async fn system(
        &self,
        company_id: Uuid,
        key: SystemCategory,
    ) -> Result<Option<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .find(|category| {
                category.company_id() == company_id && category.system_key() == Some(key)
            })
            .cloned())
    }

    async fn system_keys(&self, company_id: Uuid) -> Result<Vec<SystemCategory>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .filter(|category| category.company_id() == company_id)
            .filter_map(Category::system_key)
            .collect())
    }

    async fn by_name(
        &self,
        company_id: Uuid,
        name: &str,
    ) -> Result<Option<Category>, RepositoryError> {
        Ok(self
            .state()
            .categories
            .iter()
            .find(|category| {
                category.company_id() == company_id
                    && !category.is_removed()
                    && category.name() == name
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        kind: Option<CategoryKind>,
        hide_payroll: bool,
        page: &PageRequest,
    ) -> Result<Page<Category>, RepositoryError> {
        let mut categories: Vec<Category> = self
            .state()
            .categories
            .iter()
            .filter(|category| category.company_id() == company_id && !category.is_removed())
            .filter(|category| kind.is_none_or(|kind| category.kind() == kind))
            .filter(|category| !hide_payroll || !category.is_payroll())
            .cloned()
            .collect();
        categories.sort_by(|a, b| {
            (a.kind().as_str(), a.name(), a.id()).cmp(&(b.kind().as_str(), b.name(), b.id()))
        });
        Ok(paginate(categories, page))
    }

    async fn name_taken(
        &self,
        company_id: Uuid,
        name: &str,
        except: Option<Uuid>,
    ) -> Result<bool, RepositoryError> {
        Ok(self.state().categories.iter().any(|category| {
            category.company_id() == company_id
                && !category.is_removed()
                && category.name() == name
                && Some(category.id()) != except
        }))
    }

    async fn in_use(&self, company_id: Uuid, id: Uuid) -> Result<bool, RepositoryError> {
        let state = self.state();
        Ok(state.titles.iter().any(|title| {
            title.company_id() == company_id && !title.is_removed() && title.category_id() == id
        }) || state.transactions.iter().any(|transaction| {
            transaction.company_id() == company_id
                && !transaction.is_removed()
                && transaction.origin() == TransactionOrigin::Manual(id)
        }))
    }

    async fn report(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        self.category_totals(company_id, from, to, false)
    }

    async fn report_without_payroll(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        self.category_totals(company_id, from, to, true)
    }
}

impl FakeFinance {
    fn category_totals(
        &self,
        company_id: Uuid,
        from: NaiveDate,
        to: NaiveDate,
        without_payroll: bool,
    ) -> Result<Vec<CategoryTotals>, RepositoryError> {
        let state = self.state();
        let within = |date: NaiveDate| date >= from && date <= to;
        let mut totals: HashMap<Uuid, (i64, i64, i64, i64, i64)> = HashMap::new();
        let not_charged = |settlement: &crate::enterprise::entities::settlement::Settlement| {
            settlement.offset_id().is_some_and(|offset_id| {
                state
                    .offsets
                    .iter()
                    .any(|offset| {
                        offset.id() == offset_id
                            && matches!(
                                offset.purpose(),
                                crate::enterprise::value_objects::offset_purpose::OffsetPurpose::NotCharged
                                    | crate::enterprise::value_objects::offset_purpose::OffsetPurpose::CreditorForgave
                                    | crate::enterprise::value_objects::offset_purpose::OffsetPurpose::IntercompanyNotCharged
                            )
                    })
            })
        };
        let of_an_advance = |settlement: &crate::enterprise::entities::settlement::Settlement| {
            state.offsets.iter().any(|offset| {
                settlement.offset_id() == Some(offset.id())
                    && offset.purpose()
                        == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::ContractAdvance
            })
        };
        let is_reversal = |settlement: &crate::enterprise::entities::settlement::Settlement| {
            state
                .offsets
                .iter()
                .any(|offset| settlement.offset_id() == Some(offset.id()) && offset.is_reversal())
        };
        for title in state
            .titles
            .iter()
            .filter(|title| title.company_id() == company_id && !title.is_removed())
            .filter(|title| !(without_payroll && is_payroll(&state, title)))
        {
            let due: i64 = title
                .installments()
                .iter()
                .filter(|installment| !title.is_reversed() && within(installment.due_on()))
                .map(|installment| {
                    let reversed: i64 = state
                        .settlements
                        .iter()
                        .filter(|settlement| {
                            settlement.title_id() == title.id()
                                && settlement.installment_number() == installment.number()
                                && !settlement.is_removed()
                                && is_reversal(settlement)
                        })
                        .map(|settlement| settlement.amount())
                        .sum();
                    installment.amount() - reversed
                })
                .sum();
            let settled = state.settlements.iter().filter(|settlement| {
                settlement.title_id() == title.id()
                    && !settlement.is_removed()
                    && !of_an_advance(settlement)
                    && within(settlement.settled_on())
            });
            let (reversed, settled): (Vec<_>, Vec<_>) =
                settled.partition(|settlement| is_reversal(settlement));
            let (waived, done): (Vec<_>, Vec<_>) = settled
                .into_iter()
                .partition(|settlement| not_charged(settlement));
            let entry = totals.entry(title.category_id()).or_default();
            entry.0 += due;
            entry.4 += reversed
                .iter()
                .map(|settlement| settlement.amount())
                .sum::<i64>();
            entry.1 += done.iter().map(|settlement| settlement.net()).sum::<i64>();
            entry.3 += done
                .iter()
                .filter(|settlement| {
                    state.offsets.iter().any(|offset| {
                        settlement.offset_id() == Some(offset.id())
                            && offset.purpose() == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::PaidByOther
                    })
                })
                .map(|settlement| settlement.amount())
                .sum::<i64>();
            entry.2 += waived
                .iter()
                .map(|settlement| settlement.amount())
                .sum::<i64>();
        }
        for transaction in state.transactions.iter().filter(|transaction| {
            transaction.company_id() == company_id
                && !transaction.is_removed()
                && within(transaction.occurred_on())
        }) {
            if let TransactionOrigin::Manual(category_id) = transaction.origin() {
                totals.entry(category_id).or_default().1 +=
                    if super::gives_an_advance_back(&state, transaction.id()) {
                        -transaction.amount()
                    } else {
                        transaction.amount()
                    };
            }
        }
        let mut categories: Vec<&Category> = state
            .categories
            .iter()
            .filter(|category| category.company_id() == company_id && !category.is_removed())
            .filter(|category| !(without_payroll && category.is_payroll()))
            .collect();
        categories.sort_by(|a, b| {
            (a.kind().as_str(), a.name(), a.id()).cmp(&(b.kind().as_str(), b.name(), b.id()))
        });
        Ok(categories
            .into_iter()
            .map(|category| {
                let (due, done, not_charged, paid_by_other, reversed) =
                    totals.get(&category.id()).copied().unwrap_or_default();
                let encontro_done = state
                    .settlements
                    .iter()
                    .filter(|settlement| {
                        !settlement.is_removed()
                            && settlement.settled_on() >= from
                            && settlement.settled_on() <= to
                            && state.titles.iter().any(|title| {
                                title.id() == settlement.title_id()
                                    && title.category_id() == category.id()
                                    && !title.is_removed()
                                    && !(without_payroll && is_payroll(&state, title))
                            })
                            && state.offsets.iter().any(|offset| {
                                settlement.offset_id() == Some(offset.id())
                                    && offset.purpose()
                                        == crate::enterprise::value_objects::offset_purpose::OffsetPurpose::Encontro
                            })
                    })
                    .map(|settlement| settlement.amount())
                    .sum();
                CategoryTotals {
                    category_id: category.id(),
                    due,
                    done,
                    not_charged,
                    paid_by_other,
                    reversed,
                    encontro_done,
                }
            })
            .collect())
    }
}
