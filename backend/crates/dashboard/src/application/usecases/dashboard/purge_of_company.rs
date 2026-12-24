use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use super::require_system;
use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, PurgeScope,
};

pub struct PurgeCompanyDashboardsRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyDashboardsResponse {
    pub data: i64,
}

pub struct PurgeCompanyDashboardsUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl PurgeCompanyDashboardsUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyDashboardsRequest,
    ) -> Result<PurgeCompanyDashboardsResponse, UseCaseError> {
        require_system(actor.caller())?;

        let scope = PurgeScope::Company(actor.company_id());
        let count = self.dashboard_repository.count(scope).await?;
        if count == 0 {
            self.dashboard_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyDashboardsResponse { data: 0 });
        }

        let action = ActionPerformed::new(
            actor,
            "dashboard.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({ "dashboards": count }));
        let purged = self
            .dashboard_repository
            .purge(scope, &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyDashboardsResponse {
            data: if purged { count } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::fakes::dashboard_repository::FakeDashboardRepository;
    use crate::enterprise::entities::card::Layout;
    use crate::enterprise::entities::dashboard::Dashboard;

    fn request() -> PurgeCompanyDashboardsRequest {
        PurgeCompanyDashboardsRequest {
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "dashboard.test",
            },
        }
    }

    #[tokio::test]
    async fn deletes_only_its_dashboards_and_audits_the_count() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let usecase = PurgeCompanyDashboardsUseCase::new(repository.clone());
        let (id, other) = (Uuid::now_v7(), Uuid::now_v7());
        for (company_id, user_id) in [(id, other), (id, id), (other, other)] {
            repository.store(Dashboard::new(company_id, user_id, Layout::default()));
        }

        let first = usecase
            .handle(&Actor::system(None, id), request())
            .await
            .unwrap();
        let again = usecase
            .handle(&Actor::system(None, id), request())
            .await
            .unwrap();

        assert_eq!((first.data, again.data), (2, 0));
        assert_eq!(
            repository.count(PurgeScope::Company(other)).await.unwrap(),
            1
        );
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "dashboard.company_purged");
        assert_eq!(actions[0].after, Some(json!({ "dashboards": 2 })));
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let id = Uuid::now_v7();

        let refused = PurgeCompanyDashboardsUseCase::new(repository)
            .handle(
                &Actor::user(None, id, id, true, Default::default()),
                request(),
            )
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("system"))));
    }
}
