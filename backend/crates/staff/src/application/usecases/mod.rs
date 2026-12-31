pub mod absence;
pub mod company_data;
pub mod employee;
#[cfg(test)]
pub(crate) mod fixtures;
pub mod salary;
pub mod time_clock;
pub mod time_punch;
pub mod time_sheet;
pub mod work_schedule;

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use shared_kernel::{Actor, CallerKind, DomainError, UseCaseError};
use uuid::Uuid;

use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::time_sheet_closing_repository::TimeSheetClosingRepository;
use crate::enterprise::entities::employee::Employee;
use crate::enterprise::value_objects::calendar::date_of;
use crate::enterprise::value_objects::month::Month;
use crate::enterprise::value_objects::pairing::ClosedMonths;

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
    employee.subject_ids()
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

async fn closed_months_of(
    closings: &dyn TimeSheetClosingRepository,
    company_id: Uuid,
    employee_ids: &[Uuid],
) -> Result<HashMap<Uuid, ClosedMonths>, UseCaseError> {
    if employee_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let mut found: HashMap<Uuid, Vec<(Month, DateTime<Utc>)>> = HashMap::new();
    for closing in closings.open_of(company_id, employee_ids).await? {
        found
            .entry(closing.employee_id())
            .or_default()
            .push((closing.month(), closing.created_at()));
    }
    Ok(found
        .into_iter()
        .map(|(employee_id, months)| (employee_id, ClosedMonths::new(months)))
        .collect())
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

    #[tokio::test]
    async fn no_audit_record_carries_a_name_a_document_a_phone_or_a_company() {
        use std::sync::Arc;

        use chrono::Duration;

        use crate::application::usecases::employee::clear_purged_partner::{
            ClearPurgedPartnerRequest, ClearPurgedPartnerUseCase,
        };
        use crate::application::usecases::employee::purge::{
            PurgeEmployeeRequest, PurgeEmployeeUseCase,
        };
        use crate::application::usecases::employee::register::{
            RegisterEmployeeRequest, RegisterEmployeeUseCase,
        };
        use crate::application::usecases::employee::remove::{
            RemoveEmployeeRequest, RemoveEmployeeUseCase,
        };
        use crate::application::usecases::employee::terminate::{
            TerminateEmployeeRequest, TerminateEmployeeUseCase,
        };
        use crate::application::usecases::employee::update::{
            UpdateEmployeeRequest, UpdateEmployeeUseCase,
        };
        use crate::application::usecases::fixtures::{at, date, days_ago, inbox, owner, system};
        use crate::application::usecases::time_punch::add::{AddPunchRequest, AddPunchUseCase};
        use crate::application::usecases::time_punch::change::{
            ChangePunchRequest, ChangePunchUseCase,
        };
        use crate::application::usecases::time_punch::disregard::{
            DisregardPunchRequest, DisregardPunchUseCase,
        };
        use crate::application::usecases::time_punch::register_own::{
            RegisterOwnPunchRequest, RegisterOwnPunchUseCase,
        };
        use crate::application::usecases::time_sheet::close::{
            CloseTimeSheetRequest, CloseTimeSheetUseCase,
        };
        use crate::application::usecases::time_sheet::reopen::{
            ReopenTimeSheetRequest, ReopenTimeSheetUseCase,
        };
        use crate::enterprise::value_objects::month::Month;

        let world = World::new();
        let store = world.store.clone();
        let partners = || Arc::new(world.partners());
        let memberships = || Arc::new(world.memberships());
        let boss = owner(world.company_id);
        let manager = world.manager(&["time_punch:update"]);

        let cassio = RegisterEmployeeUseCase::new(
            store.clone(),
            partners(),
            memberships(),
            world.salary_ports_now(),
        )
        .handle(
            &boss,
            RegisterEmployeeRequest {
                partner_id: world.cassio_partner,
                kind: Some("day_laborer".to_string()),
                user_id: Some(world.manager_user),
                job_title: Some("Colheita".to_string()),
                admitted_on: Some(date("2024-03-01")),
                notes: Some("Anotação".to_string()),
                salary: None,
                pay_day: None,
                salary_category_id: None,
                previous_month_paid: None,
                expected_to_punch: None,
                cost_center_id: None,
            },
        )
        .await
        .unwrap()
        .data;
        UpdateEmployeeUseCase::new(
            store.clone(),
            store.clone(),
            partners(),
            memberships(),
            world.salary_ports_now(),
        )
        .handle(
            &boss,
            UpdateEmployeeRequest {
                job_title: Some("Colheita de soja".to_string()),
                ..UpdateEmployeeRequest::new(cassio.id())
            },
        )
        .await
        .unwrap();
        TerminateEmployeeUseCase::new(
            store.clone(),
            store.clone(),
            partners(),
            memberships(),
            world.salary_ports_now(),
        )
        .handle(
            &boss,
            TerminateEmployeeRequest {
                id: cassio.id(),
                terminated_on: Some(date("2025-02-28")),
            },
        )
        .await
        .unwrap();
        RemoveEmployeeUseCase::new(
            store.clone(),
            store.clone(),
            partners(),
            memberships(),
            world.salary_ports_now(),
        )
        .handle(&boss, RemoveEmployeeRequest { id: cassio.id() })
        .await
        .unwrap();
        PurgeEmployeeUseCase::new(
            store.clone(),
            store.clone(),
            partners(),
            memberships(),
            store.clone(),
        )
        .handle(&boss, PurgeEmployeeRequest { id: cassio.id() })
        .await
        .unwrap();

        let own = RegisterOwnPunchUseCase::new(
            store.clone(),
            store.clone(),
            store.clone(),
            Arc::new(crate::application::ports::fakes::clock::FixedClock(
                chrono::Utc::now(),
            )),
        )
        .handle(&world.jose_actor(), RegisterOwnPunchRequest::default())
        .await
        .unwrap()
        .data;
        let added =
            AddPunchUseCase::new(store.clone(), store.clone(), store.clone(), memberships())
                .handle(
                    &manager,
                    AddPunchRequest {
                        retry: None,
                        employee_id: world.jose.id(),
                        punched_at: Some(at(days_ago(2), "08:00")),
                        reason: Some("Esqueceu de bater a entrada".to_string()),
                    },
                )
                .await
                .unwrap()
                .data;
        ChangePunchUseCase::new(store.clone(), store.clone(), store.clone(), memberships())
            .handle(
                &manager,
                ChangePunchRequest {
                    id: added.id(),
                    punched_at: Some(at(days_ago(2), "08:10")),
                    reason: Some("Chegou mais tarde".to_string()),
                    version: None,
                },
            )
            .await
            .unwrap();
        DisregardPunchUseCase::new(store.clone(), store.clone(), store.clone(), memberships())
            .handle(
                &manager,
                DisregardPunchRequest {
                    id: own.id(),
                    reason: Some("Marcação em duplicidade".to_string()),
                },
            )
            .await
            .unwrap();
        let last_month = Month::of(Month::of(days_ago(0)).first_day() - Duration::days(1));
        CloseTimeSheetUseCase::new(store.clone(), world.sources())
            .handle(
                &manager,
                CloseTimeSheetRequest {
                    employee_id: world.maria.id(),
                    month: last_month.label(),
                    signed_on: Some(days_ago(0)),
                    confirm_long_days: false,
                    confirm_roles_to_check: false,
                    long_nights: Vec::new(),
                },
            )
            .await
            .unwrap();
        ReopenTimeSheetUseCase::new(store.clone(), store.clone(), memberships())
            .handle(
                &boss,
                ReopenTimeSheetRequest {
                    employee_id: world.maria.id(),
                    month: last_month.label(),
                    reason: Some("Faltou conferir".to_string()),
                },
            )
            .await
            .unwrap();
        ClearPurgedPartnerUseCase::new(store.clone())
            .handle(
                &system(world.company_id),
                ClearPurgedPartnerRequest {
                    partner_id: world.jose.partner_id(),
                    inbox: inbox("staff.PartnerPurged"),
                },
            )
            .await
            .unwrap();

        let actions = world.store.actions();
        let text = serde_json::to_string(&actions).unwrap();
        assert_eq!(actions.len(), 12);
        for forbidden in [
            "José da Silva",
            "Maria Souza",
            "Antônio Lima",
            "Cassio Pereira",
            "Ana Gestora",
            "Cerealista",
            "52998224725",
            "11144477735",
            "28625587887",
            "14999999999",
            "14977777777",
            "12345678000195",
        ] {
            assert!(!text.contains(forbidden), "{forbidden}");
        }
        for action in &actions {
            assert!(!action.subject_ids.is_empty() || action.action == "staff.partner_purged");
        }
    }
}
