use std::sync::Arc;

use chrono::{DateTime, Days, NaiveDate, SubsecRound, Utc};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::{TitleRepository, TitleTotals};
use crate::enterprise::value_objects::brasilia;

pub(crate) struct SummarizeTitlesRequest;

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

        let as_of = Utc::now().trunc_subsecs(0);
        let today = brasilia::date_of(as_of);
        let until = today.checked_add_days(Days::new(7)).unwrap_or(today);
        let totals = self
            .title_repository
            .summarize(actor.company_id(), today, until)
            .await?;

        Ok(SummarizeTitlesResponse {
            data: TitleSummary {
                date: today,
                as_of,
                totals,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use chrono::Duration;
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeFinance;
    use crate::application::repositories::{DueTotal, DueTotals};
    use crate::application::usecases::support::{is_forbidden, owner, restricted};
    use crate::enterprise::entities::{Title, TitleDraft};
    use crate::enterprise::value_objects::{TitleKind, TitleOrigin};

    fn title(
        fake: &FakeFinance,
        company_id: Uuid,
        kind: TitleKind,
        installments: &[(i64, i64)],
    ) -> Title {
        let today = brasilia::today();
        let title = Title::new(
            company_id,
            TitleDraft {
                kind,
                partner_id: Uuid::now_v7(),
                description: "Título".into(),
                category_id: Uuid::now_v7(),
                origin: TitleOrigin::Manual,
                installments: installments
                    .iter()
                    .map(|(days, amount)| (today + Duration::days(*days), *amount))
                    .collect(),
            },
            Utc::now(),
        )
        .unwrap();
        fake.add_title(title.clone());
        title
    }

    fn total(count: i64, amount: i64) -> DueTotal {
        DueTotal { count, amount }
    }

    #[tokio::test]
    async fn sums_what_is_still_owed_by_due_date_and_kind() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        title(
            &fake,
            company_id,
            TitleKind::Payable,
            &[
                (-30, 1000),
                (-1, 500),
                (0, 250),
                (1, 100),
                (7, 50),
                (8, 9999),
            ],
        );
        let mut partial = title(&fake, company_id, TitleKind::Receivable, &[(-2, 1000)]);
        partial.settle(1, 400).unwrap();
        let mut paid = title(
            &fake,
            company_id,
            TitleKind::Receivable,
            &[(-3, 700), (3, 300)],
        );
        paid.settle(1, 700).unwrap();
        {
            let mut state = fake.state();
            state
                .titles
                .retain(|t| t.id() != partial.id() && t.id() != paid.id());
            state.titles.push(partial);
            state.titles.push(paid);
        }
        let mut removed = title(&fake, company_id, TitleKind::Receivable, &[(0, 800)]);
        removed.discard(Utc::now()).unwrap();
        {
            let mut state = fake.state();
            state.titles.retain(|t| t.id() != removed.id());
            state.titles.push(removed);
        }
        title(&fake, Uuid::now_v7(), TitleKind::Payable, &[(-1, 123)]);
        let usecase = SummarizeTitlesUseCase::new(fake.clone());

        let summary = usecase
            .handle(&owner(company_id), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.date, brasilia::date_of(summary.as_of));
        assert_eq!(
            summary.totals.payable,
            DueTotals {
                overdue: total(2, 1500),
                due_today: total(1, 250),
                next_7_days: total(2, 150),
            }
        );
        assert_eq!(
            summary.totals.receivable,
            DueTotals {
                overdue: total(1, 600),
                due_today: total(0, 0),
                next_7_days: total(1, 300),
            }
        );
    }

    #[tokio::test]
    async fn a_company_without_titles_gets_zeros() {
        let fake = FakeFinance::new();
        let usecase = SummarizeTitlesUseCase::new(fake);

        let summary = usecase
            .handle(&owner(Uuid::now_v7()), SummarizeTitlesRequest)
            .await
            .unwrap()
            .data;

        assert_eq!(summary.totals, TitleTotals::default());
    }

    #[tokio::test]
    async fn requires_title_read() {
        let fake = FakeFinance::new();
        let company_id = Uuid::now_v7();
        let usecase = SummarizeTitlesUseCase::new(fake);

        let without = usecase
            .handle(
                &restricted(company_id, &["account:read"]),
                SummarizeTitlesRequest,
            )
            .await;
        let with = usecase
            .handle(
                &restricted(company_id, &["title:read"]),
                SummarizeTitlesRequest,
            )
            .await;
        let key = usecase
            .handle(
                &Actor::integration(
                    None,
                    Uuid::now_v7(),
                    company_id,
                    BTreeSet::from(["title:read".to_string()]),
                ),
                SummarizeTitlesRequest,
            )
            .await;

        assert!(is_forbidden(&without));
        assert!(with.is_ok());
        assert!(key.is_ok());
    }
}
