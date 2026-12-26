use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use shared_kernel::value_objects::CompanyKind;
use shared_kernel::{Actor, DomainError, UseCaseError, now};
use tokio::time::Instant;
use uuid::Uuid;

use super::preview::{add_unsaved, check_unsaved};
use super::{member, open_reader};
use crate::application::evaluation::card_value::CardState;
use crate::application::evaluation::chart::{ChartValue, Drawn};
use crate::application::evaluation::chart_evaluator::{evaluate_chart, refusal};
use crate::application::evaluation::history::evaluate_history;
use crate::application::evaluation::timings::EvaluationTimings;
use crate::application::ports::evaluation_sources::EvaluationSources;
use crate::application::repositories::traits::dashboard_repository::DashboardRepository;
use crate::enterprise::entities::card::{Card, Slot};
use crate::enterprise::entities::chart_card::ChartCard;
use crate::enterprise::entities::dashboard::Dashboard;
use crate::enterprise::entities::references::{Board, References};
use crate::enterprise::value_objects::card_field::PREVIEW;
use crate::enterprise::value_objects::formula::{MetricLeaf, invalid};

pub enum PreviewedChart {
    Unsaved(Box<ChartCard>),
    /// A number card, for its past months, and the unsaved cards its formula needs. They win over
    /// the stored ones.
    UnsavedNumber {
        card: Box<Card>,
        uses: Vec<Card>,
    },
    Stored(Uuid),
}

pub struct PreviewChartRequest {
    pub company_kind: CompanyKind,
    pub chart: PreviewedChart,
}

enum Previewed {
    Chart(ChartCard),
    Number {
        id: Uuid,
        field: &'static str,
        unsaved: HashSet<Uuid>,
        board: Board,
    },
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
        let version = stored.as_ref().map_or(0, Dashboard::version);
        let board = || {
            stored
                .as_ref()
                .map(|stored| stored.layout().board())
                .unwrap_or_default()
        };
        let previewed = match request.chart {
            PreviewedChart::Unsaved(card) => Previewed::Chart(*card),
            PreviewedChart::UnsavedNumber { card, uses } => {
                let id = card.id();
                let mut board = board();
                let unsaved = add_unsaved(&mut board, *card, uses)?;
                Previewed::Number {
                    id,
                    field: PREVIEW.formula,
                    unsaved,
                    board,
                }
            }
            PreviewedChart::Stored(id) => {
                match stored.as_ref().and_then(|stored| stored.layout().slot(id)) {
                    Some(Slot::Chart(card)) => Previewed::Chart(card.clone()),
                    Some(Slot::Readable(_)) => Previewed::Number {
                        id,
                        field: "card_id",
                        unsaved: HashSet::new(),
                        board: board(),
                    },
                    Some(Slot::Unsupported(_)) | None => {
                        return Err(UseCaseError::NotFound("dashboard_card"));
                    }
                }
            }
        };
        let evaluated_at = now();
        let data = match previewed {
            Previewed::Chart(card) => ChartValue {
                id: card.id(),
                drawn: self
                    .chart(actor, request.company_kind, &card, evaluated_at)
                    .await?,
            },
            Previewed::Number {
                id,
                field,
                unsaved,
                board,
            } => {
                let figures = past_figures(&board, id, field)?;
                let is_readable = |leaf: &MetricLeaf| leaf.metric().month_end_readable_by(actor);
                let drawn = if figures.iter().all(is_readable) {
                    self.history(
                        actor,
                        request.company_kind,
                        id,
                        &unsaved,
                        &board,
                        evaluated_at,
                    )
                    .await?
                    .ok_or_else(|| {
                        invalid(field, "Escolha uma safra para ver os meses passados.")
                    })?
                } else {
                    Err(CardState::NoPermission)
                };
                ChartValue { id, drawn }
            }
        };
        Ok(PreviewChartResponse {
            data,
            version,
            evaluated_at,
        })
    }

    async fn chart(
        &self,
        actor: &Actor,
        kind: CompanyKind,
        card: &ChartCard,
        at: DateTime<Utc>,
    ) -> Result<Result<Drawn, CardState>, UseCaseError> {
        if let Some(refusal) = refusal(card.ready().id(), actor, kind) {
            return Ok(Err(refusal));
        }
        let started = Instant::now();
        let mut reader = open_reader(&self.sources, actor, at).await?;
        let chart = evaluate_chart(&mut reader, actor, kind, card.ready()).await;
        self.timings.record_chart(started.elapsed());
        Ok(chart.map(|chart| Drawn::Chart(Box::new(chart))))
    }

    /// `None` when the card has a value for each harvest, and not one.
    async fn history(
        &self,
        actor: &Actor,
        kind: CompanyKind,
        id: Uuid,
        unsaved: &HashSet<Uuid>,
        board: &Board,
        at: DateTime<Utc>,
    ) -> Result<Option<Result<Drawn, CardState>>, UseCaseError> {
        let started = Instant::now();
        let mut reader = open_reader(&self.sources, actor, at).await?;
        check_unsaved(&mut reader, actor, board, unsaved, id).await?;
        let history = evaluate_history(&mut reader, actor, kind, id, board).await;
        self.timings.record_chart(started.elapsed());
        Ok(history
            .map(|history| history.map(|history| Drawn::History(Box::new(history))))
            .transpose())
    }
}

/// The figures of the card, all with past months. A card that uses a removed or unusable one is
/// not refused here: its state says so.
fn past_figures(
    board: &Board,
    id: Uuid,
    field: &'static str,
) -> Result<Vec<MetricLeaf>, DomainError> {
    let references = References::new(board, &|_| false);
    let figures = references.metrics(id);
    let has_no_figure = figures.is_empty() && references.resolve(id).is_ok();
    if has_no_figure || !figures.iter().all(MetricLeaf::has_month_end) {
        return Err(invalid(
            field,
            "Só cards com o saldo das contas, o estoque próprio ou a lousa mostram os meses passados.",
        ));
    }
    Ok(figures)
}
