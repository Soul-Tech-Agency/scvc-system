use async_trait::async_trait;
use chrono::NaiveDate;
use shared_kernel::{Actor, RepositoryError};
use uuid::Uuid;

use crate::enterprise::value_objects::competence::IgnoredNote;
use crate::enterprise::value_objects::competence_plan::Plan;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecomputeScope {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub purchase_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanRequest {
    pub company_id: Uuid,
    pub scope: RecomputeScope,
    pub force: bool,
    pub today: NaiveDate,
}

pub struct ApplyRequest {
    pub plan: PlanRequest,
    pub plan_digest: String,
    pub run_id: Uuid,
    pub actor: Actor,
    pub category_id: Uuid,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub plan: Plan,
    pub ignored: Vec<(Uuid, IgnoredNote)>,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recomputed {
    Planned(Planned),
    TooLarge(i64),
    NotFound,
    PlanChanged,
}

pub struct RefreshRequest {
    pub actor: Actor,
    pub purchase_ids: Vec<Uuid>,
    pub replay: bool,
    pub requested_by: Option<Uuid>,
    pub category_id: Uuid,
    pub today: NaiveDate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    Done,
    Busy,
}

/// ADR 0028 Delta 1 §2, Delta 2 §2: moves competence under lock 1, for the owner's recompute
/// (exclusive) and the `WithholdingCompetenceStale` subscriber (shared, try).
#[async_trait]
pub trait CompetenceMover: Send + Sync {
    async fn dry_run(&self, request: &PlanRequest) -> Result<Recomputed, RepositoryError>;

    async fn apply(&self, request: &ApplyRequest) -> Result<Recomputed, RepositoryError>;

    async fn refresh(&self, request: &RefreshRequest) -> Result<Refreshed, RepositoryError>;
}
