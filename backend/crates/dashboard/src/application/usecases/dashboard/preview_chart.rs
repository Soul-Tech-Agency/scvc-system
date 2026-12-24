use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::{Actor, UseCaseError, now};
use tokio::time::Instant;
use uuid::Uuid;

use super::{member, open_reader, wrong_kind};
use crate::application::evaluation::card_value::CardState;
use crate::application::evaluation::chart::ChartValue;
use crate::application::evaluation::chart_evaluator::evaluate_chart;
use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::Slot;
use crate::enterprise::entities::chart_card::ChartCard;
use crate::enterprise::entities::dashboard::Dashboard;

pub enum PreviewedChart {
    Unsaved(Box<ChartCard>),
    Stored(Uuid),
}

pub struct PreviewChartRequest {
    pub chart: PreviewedChart,
}

pub struct PreviewChartResponse {
    pub data: ChartValue,
    pub version: i32,
    pub evaluated_at: DateTime<Utc>,
}

pub struct PreviewChartUseCase {
    dashboard_repository: Arc<dyn DashboardRepository>,
    sources: Arc<dyn EvaluationSources>,
    timings: Arc<EvaluationTimings>,
}

impl PreviewChartUseCase {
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
        request: PreviewChartRequest,
    ) -> Result<PreviewChartResponse, UseCaseError> {
        let user_id = member(actor)?;
        let stored = self
            .dashboard_repository
            .find(actor.company_id(), user_id)
            .await?;
        let card = match request.chart {
            PreviewedChart::Unsaved(card) => *card,
            PreviewedChart::Stored(id) => {
                match stored.as_ref().and_then(|stored| stored.layout().slot(id)) {
                    Some(Slot::Chart(card)) => card.clone(),
                    Some(Slot::Readable(_)) => return Err(wrong_kind("card_id").into()),
                    Some(Slot::Unsupported(_)) | None => {
                        return Err(UseCaseError::NotFound("dashboard_card"));
                    }
                }
            }
        };
        let evaluated_at = now();
        let chart = if card.ready().id().readable_by(actor) {
            let started = Instant::now();
            let mut reader = open_reader(&self.sources, actor, evaluated_at).await?;
            let chart = evaluate_chart(&mut reader, actor, card.ready()).await;
            self.timings.record(1, 1, started.elapsed());
            chart
        } else {
            Err(CardState::NoPermission)
        };
        Ok(PreviewChartResponse {
            data: ChartValue {
                id: card.id(),
                chart,
            },
            version: stored.as_ref().map_or(0, Dashboard::version),
            evaluated_at,
        })
    }
}
