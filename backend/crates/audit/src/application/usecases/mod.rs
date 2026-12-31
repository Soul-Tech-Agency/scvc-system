pub mod anonymize_records;
pub mod change_record;
pub mod ensure_partitions;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod request_record;

use std::collections::HashMap;

use shared_kernel::{CallerKind, Origin, UseCaseError};
use uuid::Uuid;

use crate::application::ports::actor_directory::ActorDirectory;

#[derive(Debug, Clone, PartialEq)]
pub struct Named<T> {
    pub record: T,
    pub actor_name: Option<String>,
}

/// `Actor::hides_pay` (#158). In the tests, `fixtures::WITHOUT_PAY` answers too: until
/// `effective_codes` opens the bills without the pay, no permission gives such an actor.
#[cfg(not(test))]
fn hides_pay(actor: &shared_kernel::Actor) -> bool {
    actor.hides_pay()
}
#[cfg(test)]
use fixtures::hides_pay;

fn require_system(origin: &impl Origin) -> Result<(), UseCaseError> {
    match origin.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

async fn name_actors<T>(
    directory: &dyn ActorDirectory,
    company_id: Uuid,
    records: Vec<T>,
    actor: impl Fn(&T) -> &CallerKind,
) -> Result<Vec<Named<T>>, UseCaseError> {
    let mut users = Vec::new();
    let mut keys = Vec::new();
    for record in &records {
        match actor(record) {
            CallerKind::User(id) => users.push(*id),
            CallerKind::Integration(id) => keys.push(*id),
            CallerKind::System | CallerKind::Anonymous => {}
        }
    }
    users.sort();
    users.dedup();
    keys.sort();
    keys.dedup();

    let user_names = if users.is_empty() {
        HashMap::new()
    } else {
        directory.user_names(&users).await?
    };
    let key_names = if keys.is_empty() {
        HashMap::new()
    } else {
        directory.integration_key_names(company_id, &keys).await?
    };

    Ok(records
        .into_iter()
        .map(|record| {
            let actor_name = match actor(&record) {
                CallerKind::User(id) => user_names.get(id).cloned(),
                CallerKind::Integration(id) => key_names.get(id).cloned(),
                CallerKind::System | CallerKind::Anonymous => None,
            };
            Named { record, actor_name }
        })
        .collect())
}
