pub mod company_data;
pub mod employee;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod time_punch;
pub mod time_sheet;

use chrono::{NaiveDate, Utc};
use shared_kernel::{Actor, CallerKind, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::calendar::date_of;

fn conflict(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Conflict {
        code,
        message: message.to_string(),
    }
}

fn rule(code: &'static str, message: &str) -> UseCaseError {
    UseCaseError::Domain(DomainError::Rule {
        code,
        message: message.to_string(),
    })
}

fn require_system(actor: &Actor) -> Result<(), UseCaseError> {
    match actor.caller().kind() {
        CallerKind::System => Ok(()),
        _ => Err(UseCaseError::Forbidden("system")),
    }
}

fn today() -> NaiveDate {
    date_of(Utc::now())
}

fn unique(ids: impl IntoIterator<Item = Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = ids.into_iter().collect();
    ids.sort();
    ids.dedup();
    ids
}

fn subjects(employee: &Employee) -> Vec<Uuid> {
    unique(
        [Some(employee.partner_id()), employee.user_id()]
            .into_iter()
            .flatten(),
    )
}

async fn own_employee(
    actor: &Actor,
    employees: &dyn EmployeeRepository,
    today: NaiveDate,
) -> Result<Option<Employee>, UseCaseError> {
    let Some(user_id) = actor.user_id() else {
        return Ok(None);
    };
    Ok(employees
        .find_current_by_user(actor.company_id(), user_id, today)
        .await?)
}

async fn require_or_hide(
    actor: &Actor,
    permission: &'static str,
    employees: &dyn EmployeeRepository,
    today: NaiveDate,
) -> Result<(), UseCaseError> {
    if actor.has(permission) {
        return Ok(());
    }
    if own_employee(actor, employees, today).await?.is_some() {
        return Err(UseCaseError::NotFound("employee"));
    }
    Err(UseCaseError::Forbidden(permission))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::repositories::fakes::store::FakeStore;
    use crate::application::usecases::fixtures::{World, integration, member};

    #[test]
    fn only_the_system_passes_require_system() {
        let company_id = Uuid::now_v7();

        assert!(require_system(&Actor::system(None, company_id)).is_ok());
        assert!(matches!(
            require_system(&fixtures::owner(company_id)),
            Err(UseCaseError::Forbidden("system"))
        ));
    }

    #[tokio::test]
    async fn a_current_employee_without_the_permission_is_told_not_found() {
        let world = World::new();
        let jose = world.jose_actor();

        assert!(matches!(
            require_or_hide(&jose, "employee:read", world.store.as_ref(), today()).await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn anyone_else_without_the_permission_is_forbidden() {
        let world = World::new();

        for actor in [
            member(world.company_id, &[]),
            integration(world.company_id, &[]),
        ] {
            assert!(matches!(
                require_or_hide(&actor, "employee:read", &FakeStore::default(), today()).await,
                Err(UseCaseError::Forbidden("employee:read"))
            ));
        }
    }
}
