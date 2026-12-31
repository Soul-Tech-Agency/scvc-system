use chrono::NaiveDate;
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::category_repository::CategoryTotals;
use crate::application::usecases::{Repositories, ensure_categories};
use crate::enterprise::entities::category::Category;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::period::DatePeriod;

pub struct CategoryReportRequest {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

pub struct CategoryReportLine {
    pub category: Category,
    pub due: i64,
    pub done: i64,
    pub not_charged: i64,
    pub paid_by_other: i64,
    pub encontro_done: i64,
    pub reversed: i64,
}

pub struct CategoryReportResponse {
    pub data: Vec<CategoryReportLine>,
    /// Only in a call of the assistant whose period isn't whole months that ended.
    pub payroll_left_out: bool,
}

pub struct CategoryReportUseCase {
    repositories: Repositories,
}

impl CategoryReportUseCase {
    pub fn new(repositories: Repositories) -> Self {
        Self { repositories }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: CategoryReportRequest,
    ) -> Result<CategoryReportResponse, UseCaseError> {
        actor.require("finance_report:read")?;
        let CategoryReportRequest { from, to } = request;
        let period = DatePeriod::new(Some(from), Some(to))?;

        ensure_categories(&self.repositories, actor).await?;
        let by_assistant = actor.caller().assistant_connection_id().is_some();
        let payroll_left_out = by_assistant && !period.covers_whole_months(today());
        let categories = &self.repositories.categories;
        let totals = if payroll_left_out {
            categories
                .report_without_payroll(actor.company_id(), from, to)
                .await?
        } else {
            categories.report(actor.company_id(), from, to).await?
        };
        let ids: Vec<_> = totals.iter().map(|totals| totals.category_id).collect();
        let categories = self
            .repositories
            .categories
            .find_many(actor.company_id(), &ids)
            .await?;

        Ok(CategoryReportResponse {
            data: totals
                .into_iter()
                .filter_map(
                    |CategoryTotals {
                         category_id,
                         due,
                         done,
                         not_charged,
                         paid_by_other,
                         reversed,
                         encontro_done,
                     }| {
                        categories
                            .iter()
                            .find(|category| category.id() == category_id)
                            .map(|category| CategoryReportLine {
                                category: category.clone(),
                                due,
                                done,
                                not_charged,
                                paid_by_other,
                                reversed,
                                encontro_done,
                            })
                    },
                )
                .collect(),
            payroll_left_out,
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{Kit, date};
    use crate::enterprise::value_objects::cash_direction::CashDirection;

    #[tokio::test]
    async fn sums_what_was_done_in_the_period_by_category() {
        let kit = Kit::new();
        let account = kit.account("Caixa", 0);
        kit.manual_transaction(&account, CashDirection::Out, 700, "2026-03-10");
        kit.manual_transaction(&account, CashDirection::Out, 300, "2026-04-10");

        let report = CategoryReportUseCase::new(kit.repositories.clone())
            .handle(
                &kit.member(&["finance_report:read"]),
                CategoryReportRequest {
                    from: date("2026-03-01"),
                    to: date("2026-03-31"),
                },
            )
            .await
            .unwrap()
            .data;

        let energy = report
            .iter()
            .find(|line| line.category.name() == "Energia")
            .unwrap();
        assert_eq!((energy.due, energy.done), (0, 700));
        assert_eq!(report.len(), 13);
    }

    #[tokio::test]
    async fn the_period_ends_after_it_starts_and_reading_needs_permission() {
        let kit = Kit::new();
        let usecase = CategoryReportUseCase::new(kit.repositories.clone());

        assert!(matches!(
            usecase
                .handle(
                    &kit.owner(),
                    CategoryReportRequest {
                        from: date("2026-03-31"),
                        to: date("2026-03-01"),
                    }
                )
                .await,
            Err(UseCaseError::Domain(DomainError::Invalid {
                field: "to",
                ..
            }))
        ));
        assert!(matches!(
            usecase
                .handle(
                    &kit.member(&["category:read"]),
                    CategoryReportRequest {
                        from: date("2026-03-01"),
                        to: date("2026-03-31"),
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("finance_report:read"))
        ));
    }
}
