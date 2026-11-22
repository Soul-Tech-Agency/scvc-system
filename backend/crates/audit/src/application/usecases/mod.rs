pub(crate) mod change_record;
pub(crate) mod partition;
pub(crate) mod records;
pub(crate) mod request_record;

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use shared_kernel::{Caller, CallerKind, RepositoryError, UseCaseError};
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;
use crate::enterprise::value_objects::ActorKind;

const MAX_REGISTER_ATTEMPTS: usize = 3;
const DEFAULT_PERIOD_DAYS: i64 = 90;

fn default_from(
    from: Option<DateTime<Utc>>,
    to: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> Option<DateTime<Utc>> {
    match (from, to) {
        (None, None) => Some(now - Duration::days(DEFAULT_PERIOD_DAYS)),
        _ => from,
    }
}

async fn actor_names(
    directory: &dyn ActorDirectory,
    company_id: Uuid,
    actors: impl IntoIterator<Item = (ActorKind, Option<Uuid>)>,
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    let mut users = Vec::new();
    let mut keys = Vec::new();
    for (kind, id) in actors {
        match (kind, id) {
            (ActorKind::User, Some(id)) if !users.contains(&id) => users.push(id),
            (ActorKind::Integration, Some(id)) if !keys.contains(&id) => keys.push(id),
            _ => {}
        }
    }
    if users.is_empty() && keys.is_empty() {
        return Ok(HashMap::new());
    }
    directory.names(company_id, &users, &keys).await
}

fn require_system(caller: &Caller) -> Result<(), UseCaseError> {
    if matches!(caller.kind(), CallerKind::System) {
        Ok(())
    } else {
        Err(UseCaseError::Forbidden("system"))
    }
}

fn purged_while_registering() -> UseCaseError {
    RepositoryError::Conflict("purged_subjects".into()).into()
}

#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;

    use shared_kernel::{Actor, Caller, CallerKind, UseCaseError};
    use uuid::Uuid;

    pub(crate) fn owner(company_id: Uuid) -> Actor {
        Actor::user(None, Uuid::now_v7(), company_id, true, BTreeSet::new())
    }

    pub(crate) fn restricted(company_id: Uuid, permissions: &[&str]) -> Actor {
        Actor::user(
            None,
            Uuid::now_v7(),
            company_id,
            false,
            permissions.iter().map(|p| p.to_string()).collect(),
        )
    }

    pub(crate) fn user_caller() -> Caller {
        Caller::new(None, CallerKind::User(Uuid::now_v7()))
    }

    pub(crate) fn is_forbidden<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::Forbidden(_)))
    }

    pub(crate) fn is_not_found<T>(result: &Result<T, UseCaseError>) -> bool {
        matches!(result, Err(UseCaseError::NotFound(_)))
    }
}
