use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, UseCaseError, now};
use tokio::time::Instant;
use uuid::Uuid;

use super::{StoredLayout, member, open_reader};
use crate::application::evaluation::card_value::CardValue;
use crate::application::evaluation::evaluator::evaluate;
use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Card;
use crate::enterprise::entities::references::{Board, References};

pub struct GetDashboardValuesRequest {
    pub company_kind: CompanyKind,
}

pub struct DashboardValues {
    pub version: i32,
    pub evaluated_at: DateTime<Utc>,
    pub cards: Vec<CardValue>,
}

pub struct GetDashboardValuesResponse {
    pub data: DashboardValues,
}

pub struct GetDashboardValuesUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
    sources: Arc<dyn EvaluationSources>,
    timings: Arc<EvaluationTimings>,
}

impl GetDashboardValuesUseCase {
    pub fn new(
        dashboard_repository: Arc<dyn DashboardRepository>,
        sources: Arc<dyn EvaluationSources>,
        timings: Arc<EvaluationTimings>,
    ) -> Self {
        Self {
            dashboard_repository,
            sources,
            timings,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetDashboardValuesRequest,
    ) -> Result<GetDashboardValuesResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored = self
            .dashboard_repository
            .find(actor.company_id(), user_id)
            .await?
            .as_ref()
            .map(StoredLayout::from)
            .unwrap_or_default();
        let evaluated_at = now();
        let started = Instant::now();
        let ids: Vec<Uuid> = stored.layout.cards().iter().map(Card::id).collect();
        let board = stored.layout.board();
        let values = if ids.is_empty() {
            Vec::new()
        } else {
            let mut reader = open_reader(&self.sources, actor, evaluated_at).await?;
            evaluate(&mut reader, actor, request.company_kind, &ids, &board).await
        };
        self.timings
            .record_numbers(ids.len(), distinct_leaves(&ids, &board), started.elapsed());
        Ok(GetDashboardValuesResponse {
            data: DashboardValues {
                version: stored.version,
                evaluated_at,
                cards: values,
            },
        })
    }
}

pub(super) fn distinct_leaves(ids: &[Uuid], board: &Board) -> usize {
    let references = References::new(board, &|_| false);
    ids.iter()
        .flat_map(|id| references.metrics(*id))
        .collect::<HashSet<_>>()
        .len()
}
