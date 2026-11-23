use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::super::{DashboardView, current, require_person};
use crate::application::repositories::LayoutRepository;
use crate::enterprise::value_objects::Scope;

pub(crate) struct GetCompanyDashboardRequest;

pub(crate) struct GetCompanyDashboardResponse {
    pub(crate) data: DashboardView,
}

pub(crate) struct GetCompanyDashboardUseCase {
    layout_repository: Arc<dyn LayoutRepository>,
}

impl GetCompanyDashboardUseCase {
    pub(crate) fn new(layout_repository: Arc<dyn LayoutRepository>) -> Self {
        Self { layout_repository }
    }

    pub(crate) async fn handle(
        &self,
        actor: &Actor,
        _request: GetCompanyDashboardRequest,
    ) -> Result<GetCompanyDashboardResponse, UseCaseError> {
        require_person(actor)?;
        actor.require_owner()?;

        let data = current(&self.layout_repository, actor, &[Scope::Company]).await?;

        Ok(GetCompanyDashboardResponse { data })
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
    async fn the_owner_reads_the_company_default_not_their_own() {
        let fake = FakeDashboard::new();
        let (company, user) = (Uuid::now_v7(), Uuid::now_v7());
        let usecase = GetCompanyDashboardUseCase::new(fake.clone());
        fake.add(saved(company, Scope::Member(user), layout()));

        let none = usecase
            .handle(&owner(company, user), GetCompanyDashboardRequest)
            .await
            .unwrap();
        fake.add(saved(company, Scope::Company, layout()));
        let default = usecase
            .handle(&owner(company, user), GetCompanyDashboardRequest)
            .await
            .unwrap();

        assert_eq!(none.data.source, Source::None);
        assert_eq!(default.data.source, Source::Company);
    }

    #[tokio::test]
    async fn only_an_owner_who_is_a_person() {
        let usecase = GetCompanyDashboardUseCase::new(FakeDashboard::new());
        let company = Uuid::now_v7();

        let restricted = usecase
            .handle(&member(company, Uuid::now_v7()), GetCompanyDashboardRequest)
            .await;
        let integration = usecase
            .handle(&key(company), GetCompanyDashboardRequest)
            .await;

        assert!(is_forbidden(&restricted, "owner"));
        assert!(is_forbidden(&integration, "user"));
    }
}
