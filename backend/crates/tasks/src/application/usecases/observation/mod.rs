pub mod get;
pub mod list;
pub mod register;
pub mod update;

use chrono::NaiveDate;
use serde_json::{Value, json};
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::observation_repository::ObservationRepository;
use crate::application::repositories::traits::unit_of_work::TaskToNumber;
use crate::application::usecases::labels::{Labels, Lookups, Needs};
use crate::application::usecases::responsibles;
use crate::application::usecases::routine_run::visible_run;
use crate::application::usecases::task::{
    PERSONAL_FIELDS as TASK_PERSONAL_FIELDS, task_state, visible_task,
};
use crate::enterprise::entities::observation::Observation;
use crate::enterprise::entities::sector::Sector;
use crate::enterprise::entities::task::{NewTask, Task, UnnumberedTask};
use crate::enterprise::value_objects::brasilia::today;
use crate::enterprise::value_objects::observation_situation::ObservationSituation;
use crate::enterprise::value_objects::people::{ACTION_RESPONSIBLE_IDS, ACTION_RESPONSIBLES};
use crate::enterprise::value_objects::person_ref::PersonRef;
use crate::enterprise::value_objects::priority::Priority;
use crate::enterprise::value_objects::record_of::RecordOf;
use crate::enterprise::value_objects::task_origin::TaskOrigin;
use crate::enterprise::value_objects::text::ACTION_TITLE;

const PERSONAL_FIELDS: [&str; 2] = ["/text", "/point"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionRequest {
    pub title: String,
    pub responsibles: Option<Vec<PersonRef>>,
    pub responsible_ids: Option<Vec<Uuid>>,
    pub deadline: Option<NaiveDate>,
    pub priority: Option<Priority>,
}

fn observation_state(observation: &Observation) -> Value {
    json!({
        "date": observation.date(),
        "record_of": {
            "kind": observation.record_of().kind(),
            "id": observation.record_of().id(),
        },
        "sector_id": observation.sector_id(),
        "point": observation.point(),
        "text": observation.text(),
        "situation": observation.situation().as_str(),
        "author_id": observation.author_id(),
    })
}

fn invalid(field: &'static str, message: impl Into<String>) -> UseCaseError {
    DomainError::Invalid {
        field,
        message: message.into(),
    }
    .into()
}

fn check_action(
    situation: ObservationSituation,
    action: Option<&ActionRequest>,
    opened: Option<&Task>,
) -> Result<(), UseCaseError> {
    match (action, opened) {
        (Some(_), _) if !situation.takes_action() => Err(invalid(
            "action",
            "Só uma observação leve, média ou grave abre uma tarefa.",
        )),
        (Some(_), Some(task)) => Err(invalid(
            "action",
            format!("Esta observação já abriu a tarefa nº {}.", task.number()),
        )),
        (None, None) if situation.requires_action() => Err(invalid(
            "action",
            "Uma observação grave precisa de uma ação.",
        )),
        _ => Ok(()),
    }
}

async fn active_sector(
    lookups: &Lookups,
    company_id: Uuid,
    sector_id: Uuid,
) -> Result<Sector, UseCaseError> {
    let sector = lookups
        .sectors
        .find(company_id, sector_id)
        .await?
        .ok_or(UseCaseError::NotFound("sector"))?;
    if sector.is_removed() {
        return Err(invalid("sector_id", "Escolha um setor ativo."));
    }
    Ok(sector)
}

struct Opening<'a> {
    observation: &'a Observation,
    action: &'a ActionRequest,
    sector: Option<&'a Sector>,
    record_task: Option<&'a Task>,
}

async fn open_task(
    lookups: &Lookups,
    actor: &Actor,
    opening: Opening<'_>,
) -> Result<TaskToNumber, UseCaseError> {
    let company_id = actor.company_id();
    let area_id = match (opening.sector, opening.record_task) {
        (Some(sector), _) => Some(sector.area_id()),
        (None, Some(task)) => task.area_id(),
        (None, None) => return Err(invalid("sector_id", "Escolha o setor.")),
    };
    let today = today();
    let choice = responsibles::choice(
        opening.action.responsibles.clone(),
        opening.action.responsible_ids.clone(),
        &ACTION_RESPONSIBLES,
        &ACTION_RESPONSIBLE_IDS,
    )?;
    let chosen = choice.is_some();
    // The default (no responsibles sent) answers on `action.responsibles` (ADR 0021 Erratum 2).
    let rules = if opening.action.responsibles.is_none() && opening.action.responsible_ids.is_some()
    {
        &ACTION_RESPONSIBLE_IDS
    } else {
        &ACTION_RESPONSIBLES
    };
    let people = match choice {
        Some(choice) => responsibles::chosen(lookups, company_id, &choice, today).await?,
        None => {
            let caretakers = opening.sector.map_or(&[][..], Sector::caretakers);
            responsibles::active(lookups, company_id, caretakers, today).await?
        }
    };
    let task = UnnumberedTask::new(NewTask {
        company_id,
        title: &ACTION_TITLE,
        title_text: &opening.action.title,
        description: None,
        notes: None,
        area_id,
        sector_id: opening.observation.sector_id(),
        requester_id: opening.observation.author_id(),
        rules,
        responsibles: &people,
        priority: opening
            .action
            .priority
            .or(opening.observation.situation().priority())
            .unwrap_or(Priority::Medium),
        deadline: opening.action.deadline,
        origin: TaskOrigin::Observation(opening.observation.id()),
    })?;
    if chosen {
        responsibles::require_current(lookups, company_id, task.responsibles(), rules.field, today)
            .await?;
    }
    let action = ActionPerformed::new(actor, "tasks.task.register", "task", task.id())
        .personal_fields(TASK_PERSONAL_FIELDS);
    Ok(TaskToNumber {
        task,
        action,
        state: task_state,
    })
}

async fn labels_of(
    lookups: &Lookups,
    actor: &Actor,
    observations: &[Observation],
) -> Result<Labels, UseCaseError> {
    let company_id = actor.company_id();
    let mut needs = Needs::default();
    needs.caller(actor.user_id());
    for observation in observations {
        needs.observation(observation);
    }
    lookups.labels(company_id, &needs, today()).await
}

async fn may_see(lookups: &Lookups, actor: &Actor, observation: &Observation) -> bool {
    if actor.user_id() == Some(observation.author_id()) {
        return true;
    }
    match observation.record_of() {
        RecordOf::Inspection => false,
        RecordOf::Task(task_id) => visible_task(lookups, actor, task_id).await.is_ok(),
        RecordOf::RoutineRun(run_id) => visible_run(lookups, actor, run_id, "observation:read")
            .await
            .is_ok(),
    }
}

pub(crate) async fn visible_observation(
    lookups: &Lookups,
    observations: &dyn ObservationRepository,
    actor: &Actor,
    id: Uuid,
) -> Result<Observation, UseCaseError> {
    let found = observations.find(actor.company_id(), id).await?;
    if actor.has("observation:read") {
        return found.ok_or(UseCaseError::NotFound("observation"));
    }
    match found {
        Some(observation) if may_see(lookups, actor, &observation).await => Ok(observation),
        _ => Err(UseCaseError::Forbidden("observation:read")),
    }
}
