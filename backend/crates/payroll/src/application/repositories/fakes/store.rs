use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Page, PageRequest, RepositoryError};
use uuid::Uuid;

use crate::application::ports::closed_months::{ClosedMonths, month_closed};
use crate::application::ports::fakes::closed_months::FakeClosedMonths;
use crate::application::repositories::traits::allocation_repository::AllocationRepository;
use crate::application::repositories::traits::charge_profile_repository::{
    ChargeProfileRepository, NOT_AFTER_LATEST,
};
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::defaults_repository::{
    Defaults, DefaultsRepository, SeededCounts,
};
use crate::application::repositories::traits::document_repository::DocumentRepository;
use crate::application::repositories::traits::guide_repository::{GuideRepository, TITLE_LINKED};
use crate::application::repositories::traits::import_repository::ImportRepository;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::repositories::traits::purge_repository::{PurgeCounts, PurgeRepository};
use crate::application::repositories::traits::revenue_code_repository::{
    CODE_EXISTS, RevenueCodeRepository,
};
use crate::application::repositories::traits::rubric_repository::{RubricRepository, RubricUsage};
use crate::application::repositories::traits::run_repository::{
    IMPORT_RECORDED, LastLine, MonthlyHistory, RUN_CHANGED, RUN_EXISTS, RunCounts, RunFilter,
    RunRepository, RunSummary,
};
use crate::enterprise::entities::allocation::Allocation;
use crate::enterprise::entities::charge_profile::{ChargeProfile, latest_live};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::document::Document;
use crate::enterprise::entities::guide::Guide;
use crate::enterprise::entities::import::{Import, Mapping};
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::entities::revenue_code::RevenueCode;
use crate::enterprise::entities::rubric::Rubric;
use crate::enterprise::entities::run::{Run, RunVersion, current};
use crate::enterprise::entities::run_document::RunDocument;
use crate::enterprise::services::allocation::{default_in_effect, effective};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::{AllocationScope, RunType, VersionKind};

pub fn conflict(constraint: &str) -> RepositoryError {
    RepositoryError::Conflict(constraint.to_string())
}

#[derive(Default)]
pub struct FakeStore {
    pub profiles: Mutex<Vec<ChargeProfile>>,
    pub rubrics: Mutex<Vec<Rubric>>,
    pub cost_centers: Mutex<Vec<CostCenter>>,
    pub runs: Mutex<Vec<Run>>,
    pub versions: Mutex<Vec<RunVersion>>,
    pub openings: Mutex<Vec<ProvisionOpening>>,
    pub documents: Mutex<Vec<Document>>,
    pub run_documents: Mutex<Vec<RunDocument>>,
    pub imports: Mutex<Vec<Import>>,
    pub mappings: Mutex<HashMap<(Uuid, Uuid), Mapping>>,
    pub inbox: Mutex<Vec<InboxEntry>>,
    pub allocations: Mutex<Vec<Allocation>>,
    pub revenue_codes: Mutex<Vec<RevenueCode>>,
    pub guides: Mutex<Vec<Guide>>,
    pub actions: Mutex<Vec<ActionPerformed>>,
    pub attach_failure: Mutex<Option<AttachFailure>>,
    pub closed_months: FakeClosedMonths,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AttachFailure {
    BeforeCommit,
    AfterCommit,
    HangsBeforeCommit,
    HangsAfterCommit,
    ReadHangs,
    Unreachable,
}

impl FakeStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    async fn ensure_open(
        &self,
        company_id: Uuid,
        competence: Competence,
    ) -> Result<(), RepositoryError> {
        let month = competence.first_day();
        match self
            .closed_months
            .closed(company_id, &[month])
            .await?
            .first()
        {
            Some(month) => Err(month_closed(*month)),
            None => Ok(()),
        }
    }

    fn record(&self, action: &ActionPerformed) {
        self.actions.lock().unwrap().push(action.clone());
    }

    pub fn actions(&self) -> Vec<ActionPerformed> {
        self.actions.lock().unwrap().clone()
    }

    pub fn action_names(&self) -> Vec<String> {
        self.actions()
            .into_iter()
            .map(|action| action.action)
            .collect()
    }

    pub fn put_profile(&self, profile: ChargeProfile) {
        self.profiles.lock().unwrap().push(profile);
    }

    pub fn put_rubric(&self, rubric: Rubric) {
        self.rubrics.lock().unwrap().push(rubric);
    }

    pub fn put_cost_center(&self, cost_center: CostCenter) {
        self.cost_centers.lock().unwrap().push(cost_center);
    }

    fn snapshot(&self, snapshots: &[Allocation]) {
        let mut allocations = self.allocations.lock().unwrap();
        for snapshot in snapshots {
            let taken = allocations.iter().any(|stored| {
                stored.is_live()
                    && stored.company_id() == snapshot.company_id()
                    && stored.employee_id() == snapshot.employee_id()
                    && stored.scope() == snapshot.scope()
                    && stored.valid_from() == snapshot.valid_from()
            });
            if !taken {
                allocations.push(snapshot.clone());
            }
        }
    }

    pub fn put_revenue_code(&self, code: RevenueCode) {
        self.revenue_codes.lock().unwrap().push(code);
    }

    fn check_import(&self, version: &RunVersion) -> Result<(), RepositoryError> {
        if version.import_id().is_some()
            && self.versions.lock().unwrap().iter().any(|stored| {
                stored.company_id() == version.company_id()
                    && stored.import_id() == version.import_id()
            })
        {
            return Err(conflict(IMPORT_RECORDED));
        }
        Ok(())
    }
}

#[async_trait]
impl ChargeProfileRepository for FakeStore {
    async fn list(&self, company_id: Uuid) -> Result<Vec<ChargeProfile>, RepositoryError> {
        let mut profiles: Vec<ChargeProfile> = self
            .profiles
            .lock()
            .unwrap()
            .iter()
            .filter(|profile| profile.company_id() == company_id)
            .cloned()
            .collect();
        profiles.sort_by_key(|profile| (profile.valid_from(), profile.created_at()));
        Ok(profiles)
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ChargeProfile>, RepositoryError> {
        Ok(self
            .profiles
            .lock()
            .unwrap()
            .iter()
            .find(|profile| profile.company_id() == company_id && profile.id() == id)
            .cloned())
    }

    async fn add(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        let company: Vec<ChargeProfile> = profiles
            .iter()
            .filter(|stored| stored.company_id() == profile.company_id())
            .cloned()
            .collect();
        if latest_live(&company).is_some_and(|latest| latest.valid_from() >= profile.valid_from()) {
            return Err(conflict(NOT_AFTER_LATEST));
        }
        profiles.push(profile.clone());
        drop(profiles);
        self.record(action);
        Ok(())
    }

    async fn supersede(
        &self,
        old: &ChargeProfile,
        replacement: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        let Some(stored) = profiles.iter_mut().find(|stored| {
            stored.company_id() == old.company_id() && stored.id() == old.id() && stored.is_live()
        }) else {
            return Err(conflict("payroll.charge_profiles"));
        };
        *stored = old.clone();
        profiles.push(replacement.clone());
        drop(profiles);
        self.record(action);
        Ok(())
    }

    async fn confirm(
        &self,
        profile: &ChargeProfile,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut profiles = self.profiles.lock().unwrap();
        let Some(stored) = profiles.iter_mut().find(|stored| {
            stored.company_id() == profile.company_id()
                && stored.id() == profile.id()
                && stored.is_live()
                && stored.pending_confirmation()
        }) else {
            return Err(conflict("payroll.charge_profiles"));
        };
        *stored = profile.clone();
        drop(profiles);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl RubricRepository for FakeStore {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RubricUsage>, RepositoryError> {
        let versions = self.versions.lock().unwrap().clone();
        let mut rubrics: Vec<RubricUsage> = self
            .rubrics
            .lock()
            .unwrap()
            .iter()
            .filter(|rubric| rubric.company_id() == company_id && rubric.deleted_at().is_none())
            .map(|rubric| RubricUsage {
                rubric: rubric.clone(),
                usage_count: versions
                    .iter()
                    .flat_map(RunVersion::employees)
                    .flat_map(|employee| employee.lines())
                    .filter(|line| line.rubric_id() == rubric.id())
                    .count() as i64,
            })
            .collect();
        rubrics.sort_by(|a, b| a.rubric.code().cmp(b.rubric.code()));
        Ok(rubrics)
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Rubric>, RepositoryError> {
        Ok(self
            .rubrics
            .lock()
            .unwrap()
            .iter()
            .find(|rubric| {
                rubric.company_id() == company_id
                    && rubric.id() == id
                    && rubric.deleted_at().is_none()
            })
            .cloned())
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<Rubric>, RepositoryError> {
        Ok(self
            .rubrics
            .lock()
            .unwrap()
            .iter()
            .filter(|rubric| rubric.company_id() == company_id && ids.contains(&rubric.id()))
            .cloned()
            .collect())
    }

    async fn register(
        &self,
        rubric: &Rubric,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut rubrics = self.rubrics.lock().unwrap();
        if rubrics.iter().any(|stored| {
            stored.company_id() == rubric.company_id()
                && stored.code() == rubric.code()
                && stored.deleted_at().is_none()
        }) {
            return Err(conflict("rubrics_code_key"));
        }
        rubrics.push(rubric.clone());
        drop(rubrics);
        self.record(action);
        Ok(())
    }

    async fn save(&self, rubric: &Rubric, action: &ActionPerformed) -> Result<(), RepositoryError> {
        let mut rubrics = self.rubrics.lock().unwrap();
        let Some(stored) = rubrics.iter_mut().find(|stored| {
            stored.company_id() == rubric.company_id()
                && stored.id() == rubric.id()
                && stored.version() == rubric.version()
        }) else {
            return Err(conflict("payroll.rubrics"));
        };
        let mut saved = rubric.clone();
        saved.mark_saved();
        *stored = saved;
        drop(rubrics);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl CostCenterRepository for FakeStore {
    async fn in_use_from(
        &self,
        company_id: Uuid,
        id: Uuid,
        _at: chrono::DateTime<chrono::Utc>,
        employee_ids: &[Uuid],
    ) -> Result<bool, RepositoryError> {
        Ok(self.allocations.lock().unwrap().iter().any(|allocation| {
            allocation.is_live()
                && allocation.company_id() == company_id
                && employee_ids.contains(&allocation.employee_id())
                && allocation
                    .split()
                    .shares()
                    .iter()
                    .any(|share| share.cost_center_id == id)
        }))
    }

    async fn remove(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut centers = self.cost_centers.lock().unwrap();
        let Some(stored) = centers.iter_mut().find(|stored| {
            stored.company_id() == cost_center.company_id()
                && stored.id() == cost_center.id()
                && stored.deleted_at().is_none()
        }) else {
            return Err(conflict("payroll.cost_centers"));
        };
        *stored = cost_center.clone();
        drop(centers);
        self.record(action);
        Ok(())
    }

    async fn list(&self, company_id: Uuid) -> Result<Vec<CostCenter>, RepositoryError> {
        let mut centers: Vec<CostCenter> = self
            .cost_centers
            .lock()
            .unwrap()
            .iter()
            .filter(|center| center.company_id() == company_id && center.deleted_at().is_none())
            .cloned()
            .collect();
        centers.sort_by(|a, b| a.name().key_str().cmp(b.name().key_str()));
        Ok(centers)
    }

    async fn list_with_removed(
        &self,
        company_id: Uuid,
    ) -> Result<Vec<CostCenter>, RepositoryError> {
        Ok(self
            .cost_centers
            .lock()
            .unwrap()
            .iter()
            .filter(|center| center.company_id() == company_id)
            .cloned()
            .collect())
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<CostCenter>, RepositoryError> {
        Ok(self
            .cost_centers
            .lock()
            .unwrap()
            .iter()
            .find(|center| {
                center.company_id() == company_id
                    && center.id() == id
                    && center.deleted_at().is_none()
            })
            .cloned())
    }

    async fn register(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut centers = self.cost_centers.lock().unwrap();
        let live = |stored: &&mut CostCenter| {
            stored.company_id() == cost_center.company_id() && stored.deleted_at().is_none()
        };
        if centers
            .iter_mut()
            .filter(live)
            .any(|stored| stored.name().key_str() == cost_center.name().key_str())
        {
            return Err(conflict("cost_centers_name_key"));
        }
        if cost_center.field_id().is_some()
            && centers
                .iter_mut()
                .filter(live)
                .any(|stored| stored.field_id() == cost_center.field_id())
        {
            return Err(conflict("cost_centers_field_key"));
        }
        centers.push(cost_center.clone());
        drop(centers);
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        cost_center: &CostCenter,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut centers = self.cost_centers.lock().unwrap();
        if centers.iter().any(|stored| {
            stored.company_id() == cost_center.company_id()
                && stored.id() != cost_center.id()
                && stored.deleted_at().is_none()
                && stored.name().key_str() == cost_center.name().key_str()
        }) {
            return Err(conflict("cost_centers_name_key"));
        }
        let Some(stored) = centers.iter_mut().find(|stored| {
            stored.company_id() == cost_center.company_id()
                && stored.id() == cost_center.id()
                && stored.version() == cost_center.version()
        }) else {
            return Err(conflict("payroll.cost_centers"));
        };
        let mut saved = cost_center.clone();
        saved.mark_saved();
        *stored = saved;
        drop(centers);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl DefaultsRepository for FakeStore {
    async fn seeded(&self, company_id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self
            .cost_centers
            .lock()
            .unwrap()
            .iter()
            .any(|center| center.company_id() == company_id && center.system_key().is_some()))
    }

    async fn seed(
        &self,
        company_id: Uuid,
        defaults: &Defaults,
        action: &(dyn Fn(SeededCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<SeededCounts, RepositoryError> {
        let mut counts = SeededCounts::default();
        {
            let mut profiles = self.profiles.lock().unwrap();
            if !profiles
                .iter()
                .any(|profile| profile.company_id() == company_id)
            {
                profiles.push(defaults.charge_profile.clone());
                counts.charge_profiles = 1;
            }
        }
        {
            let mut rubrics = self.rubrics.lock().unwrap();
            if !rubrics
                .iter()
                .any(|rubric| rubric.company_id() == company_id)
            {
                rubrics.extend(defaults.rubrics.iter().cloned());
                counts.rubrics = defaults.rubrics.len() as u64;
            }
        }
        {
            let mut centers = self.cost_centers.lock().unwrap();
            if !centers
                .iter()
                .any(|center| center.company_id() == company_id && center.system_key().is_some())
            {
                centers.push(defaults.administrative.clone());
                counts.cost_centers = 1;
            }
        }
        if counts.any() {
            self.record(&action(counts));
        }
        Ok(counts)
    }
}

#[async_trait]
impl RunRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Run>, RepositoryError> {
        Ok(self
            .runs
            .lock()
            .unwrap()
            .iter()
            .find(|run| run.company_id() == company_id && run.id() == id)
            .cloned())
    }

    async fn find_by_key(
        &self,
        company_id: Uuid,
        competence: Competence,
        run_type: RunType,
        label: Option<&str>,
    ) -> Result<Option<Run>, RepositoryError> {
        Ok(self
            .runs
            .lock()
            .unwrap()
            .iter()
            .find(|run| {
                run.company_id() == company_id
                    && run.competence() == competence
                    && run.run_type() == run_type
                    && run.label() == label
            })
            .cloned())
    }

    async fn list(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
        page: &PageRequest,
    ) -> Result<Page<RunSummary>, RepositoryError> {
        let runs = self.runs.lock().unwrap().clone();
        let versions = self.versions.lock().unwrap().clone();
        let mut summaries: Vec<RunSummary> = runs
            .into_iter()
            .filter(|run| run.company_id() == company_id)
            .filter(|run| filter.from.is_none_or(|from| run.competence() >= from))
            .filter(|run| filter.to.is_none_or(|to| run.competence() <= to))
            .filter(|run| filter.run_type.is_none_or(|kind| run.run_type() == kind))
            .filter_map(|run| {
                let own: Vec<RunVersion> = versions
                    .iter()
                    .filter(|version| version.run_id() == run.id())
                    .cloned()
                    .collect();
                let latest = current(&own)?.clone();
                Some(RunSummary {
                    current_number: latest.number(),
                    void: latest.is_void(),
                    totals: latest.totals(),
                    reported: latest.reported(),
                    employees: latest.employees().len() as i64,
                    run,
                })
            })
            .collect();
        summaries.sort_by(|a, b| {
            (b.run.competence(), b.run.created_at(), b.run.id()).cmp(&(
                a.run.competence(),
                a.run.created_at(),
                a.run.id(),
            ))
        });
        let total = summaries.len() as i64;
        let items = summaries
            .into_iter()
            .skip(page.offset() as usize)
            .take(page.limit() as usize)
            .collect();
        Ok(Page { items, total })
    }

    async fn counts(
        &self,
        company_id: Uuid,
        filter: &RunFilter,
    ) -> Result<RunCounts, RepositoryError> {
        let all = RunRepository::list(
            self,
            company_id,
            filter,
            &PageRequest::new(Some(1), Some(100)).unwrap(),
        )
        .await?
        .items;
        Ok(RunCounts {
            total: all.len() as i64,
            void: all.iter().filter(|run| run.void).count() as i64,
            differs: all
                .iter()
                .filter(|run| !run.void && !run.totals_match())
                .count() as i64,
        })
    }

    async fn monthly_history(&self, company_id: Uuid) -> Result<MonthlyHistory, RepositoryError> {
        let runs = self.runs.lock().unwrap().clone();
        let versions = self.versions.lock().unwrap().clone();
        let mut history = MonthlyHistory {
            first_run: runs
                .iter()
                .filter(|run| run.company_id() == company_id)
                .map(Run::competence)
                .min(),
            ..MonthlyHistory::default()
        };
        for run in runs
            .iter()
            .filter(|run| run.company_id() == company_id && run.run_type() == RunType::Monthly)
        {
            let own: Vec<RunVersion> = versions
                .iter()
                .filter(|version| version.run_id() == run.id())
                .cloned()
                .collect();
            if current(&own).is_some_and(|latest| latest.kind() == VersionKind::Recorded) {
                history.recorded_monthly.insert(run.competence());
            }
        }
        Ok(history)
    }

    async fn last_monthly_lines(
        &self,
        company_id: Uuid,
        employee_ids: &[Uuid],
    ) -> Result<HashMap<Uuid, LastLine>, RepositoryError> {
        let runs = self.runs.lock().unwrap().clone();
        let versions = self.versions.lock().unwrap().clone();
        let mut latest: BTreeMap<
            Uuid,
            (
                crate::enterprise::value_objects::competence::Competence,
                LastLine,
            ),
        > = BTreeMap::new();
        for run in runs
            .iter()
            .filter(|run| run.company_id() == company_id && run.run_type() == RunType::Monthly)
        {
            let own: Vec<RunVersion> = versions
                .iter()
                .filter(|version| version.run_id() == run.id())
                .cloned()
                .collect();
            let Some(version) = current(&own).filter(|version| !version.is_void()) else {
                continue;
            };
            for employee in version.employees() {
                if !employee_ids.contains(&employee.employee_id()) {
                    continue;
                }
                let newer = latest
                    .get(&employee.employee_id())
                    .is_none_or(|(competence, _)| run.competence() > *competence);
                if newer {
                    latest.insert(
                        employee.employee_id(),
                        (
                            run.competence(),
                            LastLine {
                                job_title: employee.job_title().to_string(),
                                base_salary: employee.base_salary(),
                                monthly_hours: employee.monthly_hours(),
                            },
                        ),
                    );
                }
            }
        }
        Ok(latest
            .into_iter()
            .map(|(id, (_, line))| (id, line))
            .collect())
    }

    async fn versions(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<RunVersion>, RepositoryError> {
        let mut versions: Vec<RunVersion> = self
            .versions
            .lock()
            .unwrap()
            .iter()
            .filter(|version| version.company_id() == company_id && version.run_id() == run_id)
            .cloned()
            .collect();
        versions.sort_by_key(RunVersion::number);
        Ok(versions)
    }

    async fn run_of_line(
        &self,
        company_id: Uuid,
        run_employee_id: Uuid,
    ) -> Result<Option<(Run, Vec<RunVersion>)>, RepositoryError> {
        let versions = self.versions.lock().unwrap().clone();
        let Some(run_id) = versions
            .iter()
            .find(|version| {
                version.company_id() == company_id
                    && version
                        .employees()
                        .iter()
                        .any(|employee| employee.id() == run_employee_id)
            })
            .map(RunVersion::run_id)
        else {
            return Ok(None);
        };
        let run = RunRepository::find(self, company_id, run_id).await?;
        let versions = RunRepository::versions(self, company_id, run_id).await?;
        Ok(run.map(|run| (run, versions)))
    }

    async fn history(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, Vec<RunVersion>)>, RepositoryError> {
        let runs = self.runs.lock().unwrap().clone();
        let versions = self.versions.lock().unwrap().clone();
        Ok(runs
            .into_iter()
            .filter(|run| {
                run.company_id() == company_id && run.competence() >= from && run.competence() <= to
            })
            .map(|run| {
                let mut own: Vec<RunVersion> = versions
                    .iter()
                    .filter(|version| version.run_id() == run.id())
                    .cloned()
                    .collect();
                own.sort_by_key(RunVersion::number);
                (run, own)
            })
            .collect())
    }

    async fn month_versions(
        &self,
        company_id: Uuid,
        from: Competence,
        to: Competence,
    ) -> Result<Vec<(Run, RunVersion)>, RepositoryError> {
        let runs = self.runs.lock().unwrap().clone();
        let versions = self.versions.lock().unwrap().clone();
        Ok(runs
            .into_iter()
            .filter(|run| {
                run.company_id() == company_id && run.competence() >= from && run.competence() <= to
            })
            .filter_map(|run| {
                let own: Vec<RunVersion> = versions
                    .iter()
                    .filter(|version| version.run_id() == run.id())
                    .cloned()
                    .collect();
                current(&own)
                    .filter(|version| !version.is_void())
                    .cloned()
                    .map(|version| (run, version))
            })
            .collect())
    }

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.ensure_open(run.company_id(), run.competence()).await?;
        let mut runs = self.runs.lock().unwrap();
        if runs.iter().any(|stored| {
            stored.company_id() == run.company_id()
                && stored.competence() == run.competence()
                && stored.run_type() == run.run_type()
                && stored.label() == run.label()
        }) {
            return Err(conflict(RUN_EXISTS));
        }
        runs.push(run.clone());
        drop(runs);
        self.check_import(version)?;
        self.versions.lock().unwrap().push(version.clone());
        self.snapshot(snapshots);
        self.record(action);
        Ok(())
    }

    async fn add_version(
        &self,
        version: &RunVersion,
        snapshots: &[Allocation],
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let competence = self
            .runs
            .lock()
            .unwrap()
            .iter()
            .find(|run| run.id() == version.run_id())
            .map(Run::competence);
        if let Some(competence) = competence {
            self.ensure_open(version.company_id(), competence).await?;
        }
        let mut versions = self.versions.lock().unwrap();
        if versions.iter().any(|stored| {
            stored.company_id() == version.company_id()
                && stored.run_id() == version.run_id()
                && stored.number() == version.number()
        }) {
            return Err(conflict(RUN_CHANGED));
        }
        if version.import_id().is_some()
            && versions.iter().any(|stored| {
                stored.company_id() == version.company_id()
                    && stored.import_id() == version.import_id()
            })
        {
            return Err(conflict(IMPORT_RECORDED));
        }
        versions.push(version.clone());
        drop(versions);
        self.snapshot(snapshots);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl ProvisionOpeningRepository for FakeStore {
    async fn list(
        &self,
        company_id: Uuid,
        employee_id: Option<Uuid>,
    ) -> Result<Vec<ProvisionOpening>, RepositoryError> {
        Ok(self
            .openings
            .lock()
            .unwrap()
            .iter()
            .filter(|opening| {
                opening.company_id() == company_id
                    && opening.superseded_at().is_none()
                    && employee_id.is_none_or(|id| opening.employee_id() == id)
            })
            .cloned()
            .collect())
    }

    async fn find(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<ProvisionOpening>, RepositoryError> {
        Ok(self
            .openings
            .lock()
            .unwrap()
            .iter()
            .find(|opening| opening.company_id() == company_id && opening.id() == id)
            .cloned())
    }

    async fn set(
        &self,
        opening: &ProvisionOpening,
        action: &(dyn for<'x> Fn(Option<&'x ProvisionOpening>) -> ActionPerformed + Send + Sync),
    ) -> Result<(), RepositoryError> {
        let mut openings = self.openings.lock().unwrap();
        let previous = openings
            .iter()
            .find(|stored| {
                stored.company_id() == opening.company_id()
                    && stored.employee_id() == opening.employee_id()
                    && stored.kind() == opening.kind()
                    && stored.superseded_at().is_none()
            })
            .cloned();
        let recorded = action(previous.as_ref());
        for stored in openings.iter_mut().filter(|stored| {
            stored.company_id() == opening.company_id()
                && stored.employee_id() == opening.employee_id()
                && stored.kind() == opening.kind()
                && stored.superseded_at().is_none()
        }) {
            *stored = ProvisionOpening::restore(
                stored.id(),
                stored.company_id(),
                stored.employee_id(),
                stored.kind(),
                stored.as_of(),
                stored.amount(),
                stored.document_id(),
                stored.created_by(),
                stored.created_at(),
                Some(Utc::now()),
            );
        }
        openings.push(opening.clone());
        drop(openings);
        self.record(&recorded);
        Ok(())
    }
}

#[async_trait]
impl DocumentRepository for FakeStore {
    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Document>, RepositoryError> {
        Ok(self
            .documents
            .lock()
            .unwrap()
            .iter()
            .find(|document| document.company_id() == company_id && document.id() == id)
            .cloned())
    }

    async fn run_documents(
        &self,
        company_id: Uuid,
        run_id: Uuid,
    ) -> Result<Vec<(RunDocument, Document)>, RepositoryError> {
        let failure = *self.attach_failure.lock().unwrap();
        if failure == Some(AttachFailure::ReadHangs) {
            std::future::pending::<()>().await;
        }
        let documents = self.documents.lock().unwrap().clone();
        Ok(self
            .run_documents
            .lock()
            .unwrap()
            .iter()
            .filter(|link| {
                link.company_id() == company_id
                    && link.run_id() == run_id
                    && link.detached().is_none()
            })
            .filter_map(|link| {
                documents
                    .iter()
                    .find(|document| document.id() == link.document_id())
                    .map(|document| (link.clone(), document.clone()))
            })
            .collect())
    }

    async fn attach_once(
        &self,
        document: &Document,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<Option<(RunDocument, Document)>, RepositoryError> {
        let attached = self.run_documents(link.company_id(), link.run_id()).await?;
        if let Some(found) = attached.into_iter().find(|(_, stored)| {
            stored.sha256() == document.sha256() && stored.purged_at().is_none()
        }) {
            return Ok(Some(found));
        }
        let failure = *self.attach_failure.lock().unwrap();
        let down = || RepositoryError::Unexpected("the database is down".into());
        if failure == Some(AttachFailure::BeforeCommit) {
            return Err(down());
        }
        if failure == Some(AttachFailure::HangsBeforeCommit) {
            std::future::pending::<()>().await;
        }
        self.documents.lock().unwrap().push(document.clone());
        self.run_documents.lock().unwrap().push(link.clone());
        self.record(action);
        if failure == Some(AttachFailure::HangsAfterCommit) {
            std::future::pending::<()>().await;
        }
        match failure {
            Some(_) => Err(down()),
            None => Ok(None),
        }
    }

    async fn is_saved(
        &self,
        company_id: Uuid,
        _run_id: Uuid,
        document_id: Uuid,
    ) -> Result<bool, RepositoryError> {
        if *self.attach_failure.lock().unwrap() == Some(AttachFailure::Unreachable) {
            return Err(RepositoryError::Unexpected("the database is down".into()));
        }
        Ok(DocumentRepository::find(self, company_id, document_id)
            .await?
            .is_some())
    }

    async fn detach(
        &self,
        link: &RunDocument,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut links = self.run_documents.lock().unwrap();
        let Some(stored) = links.iter_mut().find(|stored| {
            stored.company_id() == link.company_id()
                && stored.id() == link.id()
                && stored.detached().is_none()
        }) else {
            return Err(conflict("payroll.run_documents"));
        };
        *stored = link.clone();
        drop(links);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl ImportRepository for FakeStore {
    async fn add(
        &self,
        document: &Document,
        import: &Import,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let failure = *self.attach_failure.lock().unwrap();
        let down = || RepositoryError::Unexpected("the database is down".into());
        if failure == Some(AttachFailure::BeforeCommit) {
            return Err(down());
        }
        if failure == Some(AttachFailure::HangsBeforeCommit) {
            std::future::pending::<()>().await;
        }
        self.documents.lock().unwrap().push(document.clone());
        self.imports.lock().unwrap().push(import.clone());
        self.record(action);
        if failure == Some(AttachFailure::HangsAfterCommit) {
            std::future::pending::<()>().await;
        }
        match failure {
            Some(_) => Err(down()),
            None => Ok(()),
        }
    }

    async fn is_saved(&self, company_id: Uuid, document_id: Uuid) -> Result<bool, RepositoryError> {
        DocumentRepository::is_saved(self, company_id, Uuid::nil(), document_id).await
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Import>, RepositoryError> {
        Ok(self
            .imports
            .lock()
            .unwrap()
            .iter()
            .find(|import| import.company_id() == company_id && import.id() == id)
            .cloned())
    }

    async fn find_mapping(
        &self,
        company_id: Uuid,
        id: Uuid,
    ) -> Result<Option<Mapping>, RepositoryError> {
        Ok(self
            .mappings
            .lock()
            .unwrap()
            .get(&(company_id, id))
            .cloned())
    }

    async fn recorded_version(
        &self,
        company_id: Uuid,
        import_id: Uuid,
    ) -> Result<Option<(Uuid, i32)>, RepositoryError> {
        Ok(self
            .versions
            .lock()
            .unwrap()
            .iter()
            .find(|version| {
                version.company_id() == company_id && version.import_id() == Some(import_id)
            })
            .map(|version| (version.run_id(), version.number())))
    }
}

#[async_trait]
impl PurgeRepository for FakeStore {
    async fn purge(
        &self,
        company_id: Uuid,
        inbox: Option<InboxEntry>,
        action: &(dyn for<'x> Fn(&'x PurgeCounts) -> ActionPerformed + Send + Sync),
    ) -> Result<Option<PurgeCounts>, RepositoryError> {
        if let Some(entry) = inbox {
            let mut seen = self.inbox.lock().unwrap();
            if seen.contains(&entry) {
                return Ok(None);
            }
            seen.push(entry);
        }
        let mut counts = PurgeCounts::new();
        macro_rules! purge {
            ($field:ident, $name:literal) => {{
                let mut rows = self.$field.lock().unwrap();
                let before = rows.len();
                rows.retain(|row| row.company_id() != company_id);
                counts.insert($name, (before - rows.len()) as u64);
            }};
        }
        purge!(versions, "run_versions");
        purge!(runs, "runs");
        purge!(run_documents, "run_documents");
        purge!(imports, "imports");
        purge!(openings, "provision_openings");
        purge!(cost_centers, "cost_centers");
        purge!(rubrics, "rubrics");
        purge!(profiles, "charge_profiles");
        purge!(documents, "documents");
        self.record(&action(&counts));
        Ok(Some(counts))
    }
}

#[async_trait]
impl RevenueCodeRepository for FakeStore {
    async fn list(&self, company_id: Uuid) -> Result<Vec<RevenueCode>, RepositoryError> {
        let mut codes: Vec<RevenueCode> = self
            .revenue_codes
            .lock()
            .unwrap()
            .iter()
            .filter(|code| code.company_id() == company_id && code.deleted_at().is_none())
            .cloned()
            .collect();
        codes.sort_by(|a, b| a.code().cmp(b.code()));
        Ok(codes)
    }

    async fn find_many(
        &self,
        company_id: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<RevenueCode>, RepositoryError> {
        Ok(self
            .revenue_codes
            .lock()
            .unwrap()
            .iter()
            .filter(|code| code.company_id() == company_id && ids.contains(&code.id()))
            .cloned()
            .collect())
    }

    async fn register(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut codes = self.revenue_codes.lock().unwrap();
        if codes.iter().any(|stored| {
            stored.company_id() == code.company_id()
                && stored.code() == code.code()
                && stored.deleted_at().is_none()
        }) {
            return Err(conflict(CODE_EXISTS));
        }
        codes.push(code.clone());
        drop(codes);
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        code: &RevenueCode,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut codes = self.revenue_codes.lock().unwrap();
        let Some(stored) = codes.iter_mut().find(|stored| {
            stored.company_id() == code.company_id()
                && stored.id() == code.id()
                && stored.version() == code.version()
        }) else {
            return Err(conflict("payroll.revenue_codes"));
        };
        let mut saved = code.clone();
        saved.mark_saved();
        *stored = saved;
        drop(codes);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl GuideRepository for FakeStore {
    async fn list(
        &self,
        company_id: Uuid,
        competence: Competence,
    ) -> Result<Vec<Guide>, RepositoryError> {
        Ok(self
            .guides
            .lock()
            .unwrap()
            .iter()
            .filter(|guide| {
                guide.company_id() == company_id
                    && guide.competence() == competence
                    && guide.is_live()
            })
            .cloned()
            .collect())
    }

    async fn find(&self, company_id: Uuid, id: Uuid) -> Result<Option<Guide>, RepositoryError> {
        Ok(self
            .guides
            .lock()
            .unwrap()
            .iter()
            .find(|guide| guide.company_id() == company_id && guide.id() == id)
            .cloned())
    }

    async fn linked_titles(
        &self,
        company_id: Uuid,
        title_ids: &[Uuid],
    ) -> Result<Vec<Uuid>, RepositoryError> {
        Ok(self
            .guides
            .lock()
            .unwrap()
            .iter()
            .filter(|guide| guide.company_id() == company_id && guide.is_live())
            .flat_map(|guide| guide.titles().iter().map(|title| title.title_id))
            .filter(|title_id| title_ids.contains(title_id))
            .collect())
    }

    async fn add(&self, guide: &Guide, action: &ActionPerformed) -> Result<(), RepositoryError> {
        self.ensure_open(guide.company_id(), guide.competence())
            .await?;
        let mut guides = self.guides.lock().unwrap();
        let taken = guides
            .iter()
            .filter(|stored| stored.company_id() == guide.company_id() && stored.is_live())
            .flat_map(|stored| stored.titles())
            .any(|title| {
                guide
                    .titles()
                    .iter()
                    .any(|new| new.title_id == title.title_id)
            });
        if taken {
            return Err(conflict(TITLE_LINKED));
        }
        guides.push(guide.clone());
        drop(guides);
        self.record(action);
        Ok(())
    }

    async fn save(
        &self,
        base_version: i64,
        guide: &Guide,
        _by: Uuid,
        _at: chrono::DateTime<Utc>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        self.ensure_open(guide.company_id(), guide.competence())
            .await?;
        let mut guides = self.guides.lock().unwrap();
        let taken = guides
            .iter()
            .filter(|stored| {
                stored.company_id() == guide.company_id()
                    && stored.is_live()
                    && stored.id() != guide.id()
            })
            .flat_map(|stored| stored.titles())
            .any(|title| {
                guide
                    .titles()
                    .iter()
                    .any(|new| new.title_id == title.title_id)
            });
        if taken && guide.is_live() {
            return Err(conflict(TITLE_LINKED));
        }
        let Some(stored) = guides.iter_mut().find(|stored| {
            stored.company_id() == guide.company_id()
                && stored.id() == guide.id()
                && stored.version() == base_version
        }) else {
            return Err(conflict("payroll.guides"));
        };
        *stored = Guide::restore(
            guide.id(),
            guide.company_id(),
            guide.competence(),
            guide.kind(),
            guide.period(),
            base_version + 1,
            guide.titles().to_vec(),
            guide.lines().to_vec(),
            guide.created_by(),
            guide.created_at(),
            guide.removed(),
        );
        drop(guides);
        self.record(action);
        Ok(())
    }
}

#[async_trait]
impl AllocationRepository for FakeStore {
    async fn list(
        &self,
        company_id: Uuid,
        employee_ids: Option<&[Uuid]>,
    ) -> Result<Vec<Allocation>, RepositoryError> {
        Ok(self
            .allocations
            .lock()
            .unwrap()
            .iter()
            .filter(|allocation| {
                allocation.company_id() == company_id
                    && employee_ids.is_none_or(|ids| ids.contains(&allocation.employee_id()))
            })
            .cloned()
            .collect())
    }

    async fn set(
        &self,
        allocations: &[Allocation],
        expected: Option<Option<Uuid>>,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        for allocation in allocations {
            self.ensure_open(allocation.company_id(), allocation.valid_from())
                .await?;
        }
        let mut stored = self.allocations.lock().unwrap();
        for allocation in allocations {
            let recorded = || {
                let (employee_id, month) = (allocation.employee_id(), allocation.valid_from());
                match allocation.scope() {
                    AllocationScope::Default => {
                        default_in_effect(&stored, employee_id, month).map(Allocation::id)
                    }
                    AllocationScope::Month => {
                        effective(&stored, employee_id, month, None, Uuid::nil(), &[]).allocation_id
                    }
                }
            };
            if expected.is_some_and(|expected| recorded() != expected) {
                return Err(conflict("allocations_key"));
            }
            for old in stored.iter_mut().filter(|old| {
                old.is_live()
                    && old.company_id() == allocation.company_id()
                    && old.employee_id() == allocation.employee_id()
                    && old.scope() == allocation.scope()
                    && old.valid_from() == allocation.valid_from()
            }) {
                *old = Allocation::restore(
                    old.id(),
                    old.company_id(),
                    old.employee_id(),
                    old.scope(),
                    old.valid_from(),
                    old.origin(),
                    old.split().clone(),
                    old.created_by(),
                    old.created_at(),
                    Some(Utc::now()),
                );
            }
            stored.push(allocation.clone());
        }
        drop(stored);
        self.record(action);
        Ok(())
    }

    async fn clear_month(
        &self,
        company_id: Uuid,
        employee_id: Uuid,
        competence: Competence,
        action: &ActionPerformed,
    ) -> Result<bool, RepositoryError> {
        self.ensure_open(company_id, competence).await?;
        let mut stored = self.allocations.lock().unwrap();
        let mut cleared = false;
        for old in stored.iter_mut().filter(|old| {
            old.is_live()
                && old.company_id() == company_id
                && old.employee_id() == employee_id
                && old.scope() == AllocationScope::Month
                && old.valid_from() == competence
        }) {
            *old = Allocation::restore(
                old.id(),
                old.company_id(),
                old.employee_id(),
                old.scope(),
                old.valid_from(),
                old.origin(),
                old.split().clone(),
                old.created_by(),
                old.created_at(),
                Some(Utc::now()),
            );
            cleared = true;
        }
        drop(stored);
        if cleared {
            self.record(action);
        }
        Ok(cleared)
    }
}
