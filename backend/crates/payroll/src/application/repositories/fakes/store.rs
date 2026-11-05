use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use shared_kernel::RepositoryError;
use shared_kernel::events::ActionPerformed;
use uuid::Uuid;

use crate::application::repositories::traits::charge_profile_repository::{
    ChargeProfileRepository, NOT_AFTER_LATEST,
};
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::repositories::traits::defaults_repository::{
    Defaults, DefaultsRepository, SeededCounts,
};
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::repositories::traits::rubric_repository::{RubricRepository, RubricUsage};
use crate::application::repositories::traits::run_repository::{
    RUN_CHANGED, RUN_EXISTS, RunRepository,
};
use crate::enterprise::entities::charge_profile::{ChargeProfile, latest_live};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::entities::rubric::Rubric;
use crate::enterprise::entities::run::{Run, RunVersion};
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::RunType;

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
    pub actions: Mutex<Vec<ActionPerformed>>,
}

impl FakeStore {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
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

    async fn record(
        &self,
        run: &Run,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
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
        self.versions.lock().unwrap().push(version.clone());
        self.record(action);
        Ok(())
    }

    async fn add_version(
        &self,
        version: &RunVersion,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut versions = self.versions.lock().unwrap();
        if versions.iter().any(|stored| {
            stored.company_id() == version.company_id()
                && stored.run_id() == version.run_id()
                && stored.number() == version.number()
        }) {
            return Err(conflict(RUN_CHANGED));
        }
        versions.push(version.clone());
        drop(versions);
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

    async fn set(
        &self,
        opening: &ProvisionOpening,
        action: &ActionPerformed,
    ) -> Result<(), RepositoryError> {
        let mut openings = self.openings.lock().unwrap();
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
        self.record(action);
        Ok(())
    }
}
