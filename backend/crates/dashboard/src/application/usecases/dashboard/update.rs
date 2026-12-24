use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError, now};

use super::product_rules::{self, product_ids};
use super::{StoredLayout, member, open_reader, read_version, stale, unreadable, write};
use crate::application::evaluation::needs::check_source_calls;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Layout;
use crate::enterprise::entities::dashboard::Dashboard;
use crate::enterprise::entities::sent_layout::{MergeError, SentLayout};
use crate::enterprise::value_objects::card_field::CardField;

pub struct UpdateDashboardRequest {
    pub version: i32,
    pub layout: SentLayout,
}

pub struct UpdateDashboardResponse {
    pub data: StoredLayout,
}

#[derive(Debug)]
pub enum UpdateDashboardError {
    Mismatch,
    UseCase(UseCaseError),
}

impl<E: Into<UseCaseError>> From<E> for UpdateDashboardError {
    fn from(error: E) -> Self {
        Self::UseCase(error.into())
    }
}

impl From<MergeError> for UpdateDashboardError {
    fn from(error: MergeError) -> Self {
        match error {
            MergeError::Mismatch => Self::Mismatch,
            MergeError::Outdated => Self::UseCase(stale()),
            MergeError::Refused(error) => Self::UseCase(error.into()),
        }
    }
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
    ) -> Result<UpdateDashboardResponse, UpdateDashboardError> {
        let user_id = member(actor)?;
        let stored =
            read_version(&self.dashboard_repository, actor, user_id, request.version).await?;
        let empty = Layout::default();
        let before = stored.as_ref().map_or(&empty, Dashboard::layout);
        self.check(actor, &request.layout).await?;
        let layout = request.layout.over(before)?;
        let data = write(
            &self.dashboard_repository,
            actor,
            user_id,
            stored.as_ref(),
            layout,
            "dashboard.dashboard.update",
        )
        .await?;
        Ok(UpdateDashboardResponse { data })
    }

    async fn check(&self, actor: &Actor, layout: &SentLayout) -> Result<(), UseCaseError> {
        let cards = layout.readable().map(|(_, card)| card);
        let ids = product_ids(cards.clone());
        let products = if ids.is_empty() {
            Default::default()
        } else {
            let mut reader = open_reader(&self.sources, actor, now()).await?;
            reader.load_products(ids).await;
            reader.products().map_err(unreadable)?.clone()
        };
        for (index, card) in layout.readable() {
            product_rules::check(actor, card, CardField::at(index), &products)?;
        }
        check_source_calls(cards, &products)?;
        Ok(())
    }
}
