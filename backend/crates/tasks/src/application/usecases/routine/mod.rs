pub mod get;
pub mod list;
pub mod register;
pub mod remove;
pub mod update;

use serde_json::{Value, json};
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::enterprise::entities::routine::Routine;
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::recurrence::{Recurrence, RecurrenceKind};

/// The recurrence as it was sent; checked only after the permission.
#[derive(Debug, Clone)]
pub struct SentRecurrence {
    pub kind: RecurrenceKind,
    pub every_days: Option<i32>,
    pub weekdays: Vec<i32>,
}

impl SentRecurrence {
    fn checked(&self) -> Result<Recurrence, DomainError> {
        Recurrence::new(self.kind, self.every_days, &self.weekdays)
    }
}

fn routine_state(routine: &Routine) -> Value {
    json!({
        "title": routine.title(),
        "area_id": routine.area_id(),
        "sector_id": routine.sector_id(),
        "responsibles": routine
            .responsibles()
            .iter()
            .map(|person| json!({"kind": person.kind(), "id": person.id()}))
            .collect::<Vec<_>>(),
        "recurrence": {
            "kind": routine.recurrence().kind().as_str(),
            "every_days": routine.recurrence().every_days(),
            "weekdays": routine.recurrence().weekdays(),
        },
        "start_date": routine.start_date(),
        "items": routine
            .items()
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        "deleted_at": routine.deleted_at(),
    })
}

async fn active_routine(
    lookups: &Lookups,
    company_id: Uuid,
    id: Uuid,
) -> Result<Routine, UseCaseError> {
    lookups
        .routines
        .find(company_id, id)
        .await?
        .filter(|routine| !routine.is_removed())
        .ok_or(UseCaseError::NotFound("routine"))
}

async fn labels_of(
    lookups: &Lookups,
    actor: &Actor,
    routines: &[Routine],
) -> Result<Labels, UseCaseError> {
    let mut needs = Needs::default();
    for routine in routines {
        needs.routine(routine);
    }
    lookups.labels(actor.company_id(), &needs, today()).await
}
