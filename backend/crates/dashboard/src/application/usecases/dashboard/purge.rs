use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, Caller, CallerKind, Origin, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::dashboard_repository::{
    DashboardRepository, PurgeScope,
};

pub struct PurgeDashboardsRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeDashboardsResponse {
    pub data: i64,
}

pub struct PurgeDashboardsUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl PurgeDashboardsUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn of_company(
        &self,
        actor: &Actor,
        request: PurgeDashboardsRequest,
    ) -> Result<PurgeDashboardsResponse, UseCaseError> {
        let company_id = actor.company_id();
        self.purge(
            actor,
            PurgeScope::Company(company_id),
            |actor| ActionPerformed::new(actor, "dashboard.company_purged", "company", company_id),
            request,
        )
        .await
    }

    pub async fn of_user(
        &self,
        caller: &Caller,
        user_id: Uuid,
        request: PurgeDashboardsRequest,
    ) -> Result<PurgeDashboardsResponse, UseCaseError> {
        self.purge(
            caller,
            PurgeScope::User(user_id),
            |caller| ActionPerformed::new(caller, "dashboard.user_purged", "user", user_id),
            request,
        )
        .await
    }

    async fn purge<O: Origin>(
        &self,
        origin: &O,
        scope: PurgeScope,
        action: impl FnOnce(&O) -> ActionPerformed,
        request: PurgeDashboardsRequest,
    ) -> Result<PurgeDashboardsResponse, UseCaseError> {
        if *origin.caller().kind() != CallerKind::System {
            return Err(UseCaseError::Forbidden("system"));
        }
        let dashboards = self.dashboard_repository.count(scope).await?;
        if dashboards == 0 {
            self.dashboard_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeDashboardsResponse { data: 0 });
        }
        let action = action(origin).after(json!({ "dashboards": dashboards }));
        let purged = self
            .dashboard_repository
            .purge(scope, &action, &request.inbox)
            .await?;
        Ok(PurgeDashboardsResponse {
            data: if purged { dashboards } else { 0 },
        })
    }
}
