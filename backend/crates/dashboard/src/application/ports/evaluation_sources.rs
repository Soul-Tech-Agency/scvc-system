use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use shared_kernel::UseCaseError;
use uuid::Uuid;

use super::field_figures::FieldFigures;
use super::finance_figures::FinanceFigures;
use super::harvest_calendar::HarvestCalendar;
use super::partner_names::PartnerNames;
use super::product_catalog::ProductCatalog;
use super::stock_figures::StockFigures;
use super::weighing_figures::WeighingFigures;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceCall {
    pub company_id: Uuid,
    pub time_limit: Duration,
}

pub trait EvaluationSession:
    FinanceFigures
    + StockFigures
    + HarvestCalendar
    + ProductCatalog
    + PartnerNames
    + WeighingFigures
    + FieldFigures
{
}

impl<T> EvaluationSession for T where
    T: FinanceFigures
        + StockFigures
        + HarvestCalendar
        + ProductCatalog
        + PartnerNames
        + WeighingFigures
        + FieldFigures
{
}

#[async_trait]
pub trait EvaluationSources: Send + Sync {
    async fn open(&self, at: DateTime<Utc>) -> Result<Box<dyn EvaluationSession>, UseCaseError>;
}
