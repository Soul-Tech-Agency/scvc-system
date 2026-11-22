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
    actors: impl IntoIterator<Item = (Uuid, ActorKind, Option<Uuid>)>,
) -> Result<HashMap<Uuid, String>, UseCaseError> {
    let mut companies: Vec<(Uuid, Vec<Uuid>, Vec<Uuid>)> = Vec::new();
    for (company_id, kind, id) in actors {
        let Some(id) = id else { continue };
        if !matches!(kind, ActorKind::User | ActorKind::Integration) {
            continue;
        }
        let index = match companies
            .iter()
            .position(|(company, _, _)| *company == company_id)
        {
            Some(index) => index,
            None => {
                companies.push((company_id, Vec::new(), Vec::new()));
                companies.len() - 1
            }
        };
        let (_, users, keys) = &mut companies[index];
        let ids = if kind == ActorKind::User { users } else { keys };
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut names = HashMap::new();
    for (company_id, users, keys) in companies {
        names.extend(directory.names(company_id, &users, &keys).await?);
    }
    Ok(names)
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
