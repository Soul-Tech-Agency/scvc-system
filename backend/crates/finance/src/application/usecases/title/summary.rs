use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::{TitleRepository, TitleTotals};
use crate::enterprise::value_objects::brasilia;

pub(crate) struct SummarizeTitlesRequest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TitleSummary {
    pub(crate) date: NaiveDate,
    pub(crate) as_of: DateTime<Utc>,
    pub(crate) totals: TitleTotals,
}

pub(crate) struct SummarizeTitlesResponse {
    pub(crate) data: TitleSummary,
}

pub(crate) struct SummarizeTitlesUseCase {
    title_repository: Arc<dyn TitleRepository>,
}

impl SummarizeTitlesUseCase {
    pub(crate) fn new(title_repository: Arc<dyn TitleRepository>) -> Self {
        Self { title_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: SummarizeTitlesRequest,
    ) -> Result<SummarizeTitlesResponse, UseCaseError> {
        actor.require("title:read")?;

        let as_of = Utc::now();
        let date = brasilia::date_of(as_of);
        let totals = self
            .title_repository
            .totals(actor.company_id(), date)
            .await?;

        Ok(SummarizeTitlesResponse {
            data: TitleSummary {
                date,
                as_of,
                totals,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::Days;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::repositories::{DueBuckets, DueTotals};
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::{Installment, Title};
    use crate::enterprise::value_objects::{TitleKind, TitleOrigin};

    fn day(offset: i64) -> NaiveDate {
        let today = brasilia::today();
        if offset >= 0 {
            today.checked_add_days(Days::new(offset as u64)).unwrap()
        } else {
            today.checked_sub_days(Days::new((-offset) as u64)).unwrap()
        }
    }

    fn add(
        fake: &FakeFinance,
        company_id: Uuid,
        kind: TitleKind,
        installments: &[(i64, i64, i64)],
        removed: bool,
    ) {
        let installments = installments
            .iter()
            .enumerate()
            .map(|(n, (offset, amount, settled))| {
                Installment::restore(n as i16 + 1, day(*offset), *amount, *settled).unwrap()
            })
            .collect();
        let title = Title::restore(
            Uuid::now_v7(),
            company_id,
            kind,
            Uuid::now_v7(),
            "Título",
            Uuid::now_v7(),
            TitleOrigin::Manual,
            installments,
            0,
            Utc::now(),
            removed.then(Utc::now),
        )
        .unwrap();
        fake.add_title(title);
    }

    fn totals(count: i64, amount: i64) -> DueTotals {
        DueTotals { count, amount }
    }

    #[tokio::test]
    async fn sums_what_is_still_owed_by_kind_and_due_bucket() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        add(
            &fake,
            company_id,
            TitleKind::Payable,
            &[(-3, 1_000, 400), (0, 500, 0), (7, 300, 0)],
            false,
        );
        add(
            &fake,
            company_id,
            TitleKind::Receivable,
            &[(-1, 200, 0), (1, 900, 100)],
            false,
        );
        let usecase = SummarizeTitlesUseCase::new(fake.clone());

        let summary = usecase
            .handle(&owner(company_id), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(
            summary.totals.payable,
            DueBuckets {
                overdue: totals(1, 600),
                due_today: totals(1, 500),
                next_7_days: totals(1, 300),
            }
        );
        assert_eq!(
            summary.totals.receivable,
            DueBuckets {
                overdue: totals(1, 200),
                due_today: totals(0, 0),
                next_7_days: totals(1, 800),
            }
        );
    }

    #[tokio::test]
    async fn ignores_settled_installments_and_those_due_after_seven_days() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        add(
            &fake,
            company_id,
            TitleKind::Payable,
            &[(-2, 700, 700), (8, 300, 0)],
            false,
        );
        let usecase = SummarizeTitlesUseCase::new(fake.clone());

        let summary = usecase
            .handle(&owner(company_id), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.totals, TitleTotals::default());
    }

    #[tokio::test]
    async fn ignores_removed_titles() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        add(&fake, company_id, TitleKind::Payable, &[(0, 500, 0)], true);
        let usecase = SummarizeTitlesUseCase::new(fake.clone());

        let summary = usecase
            .handle(&owner(company_id), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.totals, TitleTotals::default());
    }

    #[tokio::test]
    async fn counts_only_the_active_company() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        add(
            &fake,
            Uuid::now_v7(),
            TitleKind::Payable,
            &[(0, 500, 0)],
            false,
        );
        let usecase = SummarizeTitlesUseCase::new(fake.clone());

        let summary = usecase
            .handle(&owner(company_id), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.totals, TitleTotals::default());
    }

    #[tokio::test]
    async fn dates_the_summary_today_in_brasilia() {
        let fake = FakeFinance::new();
        let usecase = SummarizeTitlesUseCase::new(fake);

        let summary = usecase
            .handle(&owner(Uuid::now_v7()), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.date, brasilia::date_of(summary.as_of));
    }

    #[tokio::test]
    async fn needs_title_read() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = SummarizeTitlesUseCase::new(fake);

        let refused = usecase
            .handle(
                &restricted(company_id, &["account:read"]),
                SummarizeTitlesRequest,
            )
            .await;
        let allowed = usecase
            .handle(
                &restricted(company_id, &["title:read"]),
                SummarizeTitlesRequest,
            )
            .await;

        assert!(is_forbidden(&refused));
        assert!(allowed.is_ok());
    }

    #[tokio::test]
    async fn an_integration_key_with_title_read_may_call_it() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = SummarizeTitlesUseCase::new(fake);
        let key = Actor::integration(
            None,
            Uuid::now_v7(),
            company_id,
            BTreeSet::from(["title:read".to_string()]),
        );

        let result = usecase.handle(&key, SummarizeTitlesRequest).await;

        assert!(result.is_ok());
    }
}
