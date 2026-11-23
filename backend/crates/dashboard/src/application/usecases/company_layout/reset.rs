use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, require_person, reset};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct ResetCompanyDashboardRequest;

pub(crate) struct ResetCompanyDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct ResetCompanyDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl ResetCompanyDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: ResetCompanyDashboardRequest,
    ) -> Result<ResetCompanyDashboardResponse, UseCaseError> {
        require_person(actor)?;
        actor.require_owner()?;

        reset(&self.layout_repository, actor, Scope::Company).await?;

        Ok(ResetCompanyDashboardResponse {
            data: DashboardView::of(None),
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::FakeDashboard;
    use crate::application::usecases::support::{is_forbidden, key, layout, member, owner, saved};
    use crate::enterprise::value_objects::Source;

    #[tokio::test]
    async fn the_owner_deletes_the_default_and_members_keep_theirs() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let default = fake.add(saved(company, Scope::Company, layout()));
        let own = fake.add(saved(company, Scope::Member(user), layout()));
        let elsewhere = fake.add(saved(Uuid::now_v7(), Scope::Company, layout()));

        let response = ResetCompanyDashboardUseCase::new(fake.clone())
            .handle(&owner(company, user), ResetCompanyDashboardRequest)
            .await
            .unwrap();

        assert_eq!(response.data.source, Source::None);
        assert_eq!(fake.layouts(), vec![own, elsewhere]);
        let action = fake.actions().pop().unwrap();
        assert_eq!(action.action, "dashboard.company_layout.reset");
        assert_eq!(action.entity_id, default.id());
    }

    #[tokio::test]
    async fn a_restricted_member_or_a_key_cannot_reset_it() {
        let fake = FakeDashboard::new();
        let company = Uuid::now_v7();
        fake.add(saved(company, Scope::Company, layout()));
        let usecase = ResetCompanyDashboardUseCase::new(fake.clone());

        let restricted = usecase
            .handle(
                &member(company, Uuid::now_v7()),
                ResetCompanyDashboardRequest,
            )
            .await;
        let integration = usecase
            .handle(&key(company), ResetCompanyDashboardRequest)
            .await;

        assert!(is_forbidden(&restricted, "owner"));
        assert!(is_forbidden(&integration, "user"));
        assert_eq!(fake.layouts().len(), 1);
    }
}
