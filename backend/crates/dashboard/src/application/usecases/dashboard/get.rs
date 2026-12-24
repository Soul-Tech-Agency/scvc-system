use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use super::{StoredLayout, member};
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;

pub struct GetDashboardResponse {
    pub data: StoredLayout,
}

pub struct GetDashboardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
}

impl GetDashboardUseCase {
    pub fn new(dashboard_repository: Arc<dyn DashboardRepository>) -> Self {
        Self {
            dashboard_repository,
        }
    }

    pub async fn handle(&self, actor: &Actor) -> Result<GetDashboardResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored = self
            .dashboard_repository
            .find(actor.company_id(), user_id)
            .await?;
        Ok(GetDashboardResponse {
            data: stored.as_ref().map(StoredLayout::from).unwrap_or_default(),
        })
    }
}
