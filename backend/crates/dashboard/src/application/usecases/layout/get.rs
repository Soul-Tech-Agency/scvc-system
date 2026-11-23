use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, current, require_person};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct GetDashboardRequest;

pub(crate) struct GetDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct GetDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl GetDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: GetDashboardRequest,
    ) -> Result<GetDashboardResponse, UseCaseError> {
        let user_id = require_person(actor)?;

        let data = current(
            &self.layout_repository,
            actor,
            &[Scope::Member(user_id), Scope::Company],
        )
        .await?;

        Ok(GetDashboardResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{empty, is_forbidden, key, layout, member, saved};
    use crate::enterprise::value_objects::Source;

    #[tokio::test]
    async fn the_member_layout_wins_over_the_company_default_then_none() {
        let fake = FakeDashboard::new();
        let (company, user, other_user) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        let usecase = GetDashboardUseCase::new(fake.clone());
        let get = |user_id| {
            let usecase = &usecase;
            async move {
                usecase
                    .handle(&member(company, user_id), GetDashboardRequest)
                    .await
                    .unwrap()
                    .data
            }
        };

        let nothing = get(user).await;
        fake.add(saved(company, Scope::Company, empty()));
        let default = get(user).await;
        let own = fake.add(saved(company, Scope::Member(user), layout()));
        let mine = get(user).await;
        let someone_else = get(other_user).await;

        assert_eq!(nothing, DashboardView::of(None));
        assert_eq!(nothing.source, Source::None);
        assert_eq!(default.source, Source::Company);
        assert_eq!(mine.source, Source::Member);
        assert_eq!(mine.layout, Some(own.layout().clone()));
        assert_eq!(mine.version, Some(1));
        assert_eq!(someone_else.source, Source::Company);
    }

    #[tokio::test]
    async fn a_layout_of_another_company_is_never_read() {
        let fake = FakeDashboard::new();
        let user = Uuid::now_v7();
        fake.add(saved(Uuid::now_v7(), Scope::Member(user), layout()));
        fake.add(saved(Uuid::now_v7(), Scope::Company, layout()));

        let response = GetDashboardUseCase::new(fake)
            .handle(&member(Uuid::now_v7(), user), GetDashboardRequest)
            .await
            .unwrap();

        assert_eq!(response.data.source, Source::None);
    }

    #[tokio::test]
    async fn an_integration_key_has_no_dashboard() {
        let result = GetDashboardUseCase::new(FakeDashboard::new())
            .handle(&key(Uuid::now_v7()), GetDashboardRequest)
            .await;

        assert!(is_forbidden(&result, "user"));
    }
}
