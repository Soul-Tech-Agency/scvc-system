use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, now};

use super::product_rules::{self, product_ids};
use super::{StoredLayout, member, open_reader, read_version, unreadable, write};
use crate::application::evaluation::needs::check_source_calls;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Layout;
use crate::enterprise::value_objects::card_field::CardField;

pub struct UpdateDashboardRequest {
    pub version: i32,
    pub layout: Layout,
}

pub struct UpdateDashboardResponse {
    pub data: StoredLayout,
}

pub struct UpdateDashboardUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
    sources: Arc<dyn EvaluationSources>,
}

impl UpdateDashboardUseCase {
    pub fn new(
        dashboard_repository: Arc<dyn DashboardRepository>,
        sources: Arc<dyn EvaluationSources>,
    ) -> Self {
        Self {
            dashboard_repository,
            sources,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateDashboardRequest,
    ) -> Result<UpdateDashboardResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored =
            read_version(&self.dashboard_repository, actor, user_id, request.version).await?;
        self.check(actor, &request.layout).await?;
        let data = write(
            &self.dashboard_repository,
            actor,
            user_id,
            stored.as_ref(),
            request.layout,
            "dashboard.dashboard.update",
        )
        .await?;
        Ok(UpdateDashboardResponse { data })
    }

    async fn check(&self, actor: &Actor, layout: &Layout) -> Result<(), UseCaseError> {
        let ids = product_ids(layout.cards());
        let products = if ids.is_empty() {
            Default::default()
        } else {
            let mut reader = open_reader(&self.sources, actor, now()).await?;
            reader.load_products(ids).await;
            reader.products().map_err(unreadable)?.clone()
        };
        for (index, card) in layout.cards().iter().enumerate() {
            product_rules::check(actor, card, CardField::at(index), &products)?;
        }
        check_source_calls(layout.cards(), &products)?;
        Ok(())
    }
}
