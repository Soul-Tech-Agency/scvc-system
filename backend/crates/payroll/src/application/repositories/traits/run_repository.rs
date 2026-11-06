use std::collections::{BTreeSet, HashMap};

use async_trait::async_trait;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::entities::run::{Run, RunVersion, Totals};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

pub const RUN_EXISTS: &str = "runs_key";
pub const RUN_CHANGED: &str = "run_versions_number_key";
pub const IMPORT_RECORDED: &str = "run_versions_import_key";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunFilter {
    pub from: Option<Competence>,
    pub to: Option<Competence>,
    pub run_type: Option<RunType>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSummary {
    pub run: Run,
    pub current_number: i32,
    pub void: bool,
    pub totals: Totals,
    pub reported: Option<Totals>,
    pub employees: i64,
}

impl RunSummary {
    pub fn totals_match(&self) -> bool {
        self.reported == Some(self.totals)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunCounts {
    pub total: i64,
    pub void: i64,
    pub differs: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastLine {
    pub job_title: String,
    pub base_salary: i64,
    pub monthly_hours: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonthlyHistory {
    pub first_run: Option<Competence>,
    pub recorded_monthly: BTreeSet<Competence>,
}

#[async_trait]
pub trait RunRepository: Send + Sync {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Run>, RepositoryError>;

    async fn find_by_key(
        &self,
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<&str>,
    ) -> Result<Option<Run>, RepositoryError>;

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
        page: &PageRequest,
    ) -> Result<Page<RunSummary>, RepositoryError>;

    async fn counts(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
    ) -> Result<RunCounts, RepositoryError>;

    async fn monthly_history(&self, company_id: Uuid) -> Result<MonthlyHistory, RepositoryError>;

    async fn last_monthly_lines(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, LastLine>, RepositoryError>;

    async fn versions(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<RunVersion>, RepositoryError>;

    async fn run_of_line(
        &self,
        company_id: Uuid,
        run_employee_id: Uuid,
    ) -> Result<Option<(Run, Vec<RunVersion>)>, RepositoryError>;

    async fn history(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, Vec<RunVersion>)>, RepositoryError>;

    async fn month_versions(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, RunVersion)>, RepositoryError>;

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;

    async fn add_version(
        &self,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError>;
}
