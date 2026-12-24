use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::{StoredLayout, member, read_version, write};
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Layout;

pub struct ResetDashboardRequest {
    pub version: i32,
}

pub struct ResetDashboardResponse {
    pub data: StoredLayout,
}

pub struct ResetDashboardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl ResetDashboardUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: ResetDashboardRequest,
    ) -> Result<ResetDashboardResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored =
            read_version(&self.dashboard_repository, actor, user_id, request.version).await?;
        let Some(stored) = stored else {
            return Ok(ResetDashboardResponse {
                data: StoredLayout::default(),
            });
        };
        let data = write(
            &self.dashboard_repository,
            actor,
            user_id,
            Some(&stored),
            Layout::default(),
            "dashboard.dashboard.reset",
        )
        .await?;
        Ok(ResetDashboardResponse { data })
    }
}
