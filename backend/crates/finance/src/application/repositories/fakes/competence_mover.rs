use std::sync::Mutex;

use async_trait::async_trait;
use shared_kernel::RepositoryError;
use uuid::Uuid;

use crate::application::repositories::traits::competence_mover::{
    ApplyRequest, CompetenceMover, PlanRequest, Planned, Recomputed, RefreshRequest, Refreshed,
};

/// Answers what the test sets and records the calls; the planner itself is tested in
/// `enterprise` and the locked path against Postgres.
#[derive(Default)]
pub struct FakeCompetenceMover {
    pub answer: Mutex<Option<Recomputed>>,
    pub busy: bool,
    pub dry_runs: Mutex<Vec<PlanRequest>>,
    pub applies: Mutex<Vec<(PlanRequest, String, Option<String>)>>,
    pub refreshes: Mutex<Vec<(Vec<Uuid>, bool)>>,
}

impl FakeCompetenceMover {
    pub fn busy() -> Self {
        Self {
            busy: true,
            ..Self::default()
        }
    }

    pub fn answering(answer: Recomputed) -> Self {
        Self {
            answer: Mutex::new(Some(answer)),
            ..Self::default()
        }
    }

    pub fn refreshed(&self) -> Vec<(Vec<Uuid>, bool)> {
        self.refreshes.lock().unwrap().clone()
    }

    fn answer(&self) -> Recomputed {
        self.answer
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(Recomputed::Planned(Planned {
                plan: Default::default(),
                ignored: Vec::new(),
                digest: String::new(),
            }))
    }
}

#[async_trait]
impl CompetenceMover for FakeCompetenceMover {
    async fn dry_run(&self, request: &PlanRequest) -> Result<Recomputed, RepositoryError> {
        self.dry_runs.lock().unwrap().push(request.clone());
        Ok(self.answer())
    }

    async fn apply(&self, request: &ApplyRequest) -> Result<Recomputed, RepositoryError> {
        self.applies.lock().unwrap().push((
            request.plan.clone(),
            request.plan_digest.clone(),
            request.note.clone(),
        ));
        Ok(self.answer())
    }

    async fn refresh(&self, request: &RefreshRequest) -> Result<Refreshed, RepositoryError> {
        if self.busy {
            return Ok(Refreshed::Busy);
        }
        self.refreshes
            .lock()
            .unwrap()
            .push((request.purchase_ids.clone(), request.replay));
        Ok(Refreshed::Done)
    }
}
