pub mod conclude;
pub mod create_due;
pub mod get;
pub mod list;
pub mod list_mine;

use std::collections::HashSet;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::application::usecases::responsibles;
use crate::enterprise::entities::routine::Routine;
use crate::enterprise::entities::routine_run::RoutineRun;
use crate::enterprise::value_objects::brasilia::today;

/// The runs due up to `today` that aren't among the ones already `made`.
pub fn missing_runs(
    routine: &Routine,
    made: &HashSet<(Uuid, NaiveDate)>,
    today: NaiveDate,
) -> Vec<RoutineRun> {
    routine
        .due_days(today)
        .into_iter()
        .filter(|day| !made.contains(&(routine.id(), *day)))
        .map(|day| RoutineRun::of(routine, day))
        .collect()
}

fn run_state(run: &RoutineRun) -> Value {
    json!({
        "routine_id": run.routine_id,
        "day": run.day,
        "title": run.title,
        "status": run.situation(run.day).as_str(),
        "concluded_at": run.conclusion.map(|conclusion| conclusion.at),
        "items": run
            .items
            .iter()
            .map(|item| json!({"text": item.text, "checked": item.checked}))
            .collect::<Vec<_>>(),
    })
}

/// The run, for who holds `permission` or is among its responsibles.
pub async fn visible_run(
    lookups: &Lookups,
    actor: &Actor,
    id: Uuid,
    permission: &'static str,
) -> Result<RoutineRun, UseCaseError> {
    let run = lookups.runs.find(actor.company_id(), id).await?;
    if actor.has(permission) {
        return run.ok_or(UseCaseError::NotFound("routine_run"));
    }
    let me = responsibles::me(lookups, actor, today()).await?;
    run.filter(|run| me.is_some_and(|me| run.is_responsible(&me)))
        .ok_or(UseCaseError::Forbidden(permission))
}

async fn labels_of(
    lookups: &Lookups,
    actor: &Actor,
    runs: &[RoutineRun],
) -> Result<Labels, UseCaseError> {
    let mut needs = Needs::default();
    needs.caller(actor.user_id());
    for run in runs {
        needs.run(run);
    }
    lookups.labels(actor.company_id(), &needs, today()).await
}
