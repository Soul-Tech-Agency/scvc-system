use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Caller, UseCaseError};
use uuid::Uuid;

use super::require_system;
use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, PurgeScope,
};

pub struct PurgeUserDashboardsRequest {
    pub user_id: Uuid,
    pub inbox: InboxEntry,
}

pub struct PurgeUserDashboardsResponse {
    pub data: i64,
}

pub struct PurgeUserDashboardsUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl PurgeUserDashboardsUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn handle(
        &self,
        caller: &Caller,
        request: PurgeUserDashboardsRequest,
    ) -> Result<PurgeUserDashboardsResponse, UseCaseError> {
        require_system(caller)?;

        let scope = PurgeScope::User(request.user_id);
        let count = self.dashboard_repository.count(scope).await?;
        if count == 0 {
            self.dashboard_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeUserDashboardsResponse { data: 0 });
        }

        let action = ActionPerformed::new(caller, "dashboard.user_purged", "user", request.user_id)
            .after(json!({ "dashboards": count }));
        let purged = self
            .dashboard_repository
            .purge(scope, &action, &request.inbox)
            .await?;

        Ok(PurgeUserDashboardsResponse {
            data: if purged { count } else { 0 },
        })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::CallerKind;

    use super::*;
    use crate::application::repositories::fakes::dashboard_repository::FakeDashboardRepository;
    use crate::enterprise::entities::card::Layout;
    use crate::enterprise::entities::dashboard::Dashboard;

    fn request(user_id: Uuid) -> PurgeUserDashboardsRequest {
        PurgeUserDashboardsRequest {
            user_id,
            inbox: InboxEntry {
                event_id: Uuid::now_v7(),
                subscriber: "dashboard.test",
            },
        }
    }

    #[tokio::test]
    async fn deletes_only_its_dashboards_and_audits_the_count() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let usecase = PurgeUserDashboardsUseCase::new(repository.clone());
        let (id, other) = (Uuid::now_v7(), Uuid::now_v7());
        for (user_id, company_id) in [(id, other), (id, id), (other, other)] {
            repository.store(Dashboard::new(company_id, user_id, Layout::default()));
        }

        let first = usecase
            .handle(&Caller::system(None), request(id))
            .await
            .unwrap();
        let again = usecase
            .handle(&Caller::system(None), request(id))
            .await
            .unwrap();

        assert_eq!((first.data, again.data), (2, 0));
        assert_eq!(repository.count(PurgeScope::User(other)).await.unwrap(), 1);
        let actions = repository.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "dashboard.user_purged");
        assert_eq!(actions[0].after, Some(json!({ "dashboards": 2 })));
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let repository = Arc::new(FakeDashboardRepository::default());
        let id = Uuid::now_v7();

        let refused = PurgeUserDashboardsUseCase::new(repository)
            .handle(&Caller::new(None, CallerKind::User(id)), request(id))
            .await;

        assert!(matches!(refused, Err(UseCaseError::Forbidden("system"))));
    }
}
