use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};

use crate::application::repositories::{CategoryRepository, CategoryTotals};
use crate::application::usecases::ensure_categories;

pub(crate) struct CategoryReportRequest {
    pub(crate) from: NaiveDate,
    pub(crate) to: NaiveDate,
}

pub(crate) struct CategoryReportResponse {
    pub(crate) data: Vec<CategoryTotals>,
}

pub(crate) struct CategoryReportUseCase {
    category_repository: Arc<dyn CategoryRepository>,
}

impl CategoryReportUseCase {
    pub(crate) fn new(category_repository: Arc<dyn CategoryRepository>) -> Self {
        Self {
            category_repository,
        }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        request: CategoryReportRequest,
    ) -> Result<CategoryReportResponse, UseCaseError> {
        actor.require("finance_report:read")?;

        if request.to < request.from {
            return Err(
                DomainError::invalid("to", "O fim do período é anterior ao início.").into(),
            );
        }
        ensure_categories(self.category_repository.as_ref(), actor).await?;
        let data = self
            .category_repository
            .report(actor.company_id(), request.from, request.to)
            .await?;

        Ok(CategoryReportResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::usecases::support::{invalid_field, owner, restricted};
    use crate::application::usecases::system_category;
    use crate::enterprise::entities::tests::date;
    use crate::enterprise::entities::{
        Settlement, Title, TitleDraft, Transaction, TransactionDraft,
    };
    use crate::enterprise::value_objects::{
        CashDirection, SystemCategory, TitleKind, TitleOrigin, TransactionOrigin,
    };

    #[tokio::test]
    async fn sums_what_is_due_and_what_was_done_in_the_period() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let freight = system_category(
            fake.as_ref(),
            &shared_kernel::Actor::system(None, company_id),
            SystemCategory::Freight,
        )
        .await
        .unwrap();
        let mut title = Title::new(
            company_id,
            TitleDraft {
                kind: TitleKind::Payable,
                partner_id: Uuid::now_v7(),
                description: "Frete".into(),
                category_id: freight,
                origin: TitleOrigin::Manual,
                installments: vec![(date("2026-02-10"), 1_000), (date("2026-03-10"), 2_000)],
            },
            Utc::now(),
        )
        .unwrap();
        title.settle(1, 1_000).unwrap();
        fake.add_title(title.clone());
        fake.add_settlement(
            Settlement::new(
                company_id,
                title.id(),
                title.kind().cash_direction(),
                1,
                Uuid::now_v7(),
                1_000,
                50,
                0,
                date("2026-02-12"),
                Utc::now(),
            )
            .unwrap(),
        );
        fake.add_transaction(
            Transaction::new(
                company_id,
                TransactionDraft {
                    account_id: Uuid::now_v7(),
                    direction: CashDirection::Out,
                    amount: 300,
                    occurred_on: date("2026-02-20"),
                    description: "Frete avulso".into(),
                    origin: TransactionOrigin::Manual(freight),
                },
                Utc::now(),
            )
            .unwrap(),
        );
        let usecase = CategoryReportUseCase::new(fake.clone());

        let report = usecase
            .handle(
                &restricted(company_id, &["finance_report:read"]),
                CategoryReportRequest {
                    from: date("2026-02-01"),
                    to: date("2026-02-28"),
                },
            )
            .await
            .unwrap();
        let backwards = usecase
            .handle(
                &owner(company_id),
                CategoryReportRequest {
                    from: date("2026-03-01"),
                    to: date("2026-02-01"),
                },
            )
            .await;

        let line = report
            .data
            .iter()
            .find(|t| t.category.id() == freight)
            .unwrap();
        assert_eq!((line.due, line.done), (1_000, 1_350));
        assert_eq!(invalid_field(&backwards), Some("to"));
    }
}
