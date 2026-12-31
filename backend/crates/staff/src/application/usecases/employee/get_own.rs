use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::{Actor, DomainError, UseCaseError};

use super::EmployeeLabels;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::{own_employee, today};
use crate::enterprise::entities::employee::Employee;

pub struct GetOwnEmployeeRequest;

fn not_admitted_yet(admitted_on: NaiveDate) -> DomainError {
    DomainError::Rule {
        code: "not_admitted_yet",
        message: format!("Seu ponto começa em {}.", admitted_on.format("%d/%m/%Y")),
    }
}

pub struct GetOwnEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
}

pub struct GetOwnEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
}

impl GetOwnEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            partner_directory,
            membership_directory,
        }
    }

    async fn without_a_record(
        &self,
        actor: &Actor,
        today: NaiveDate,
    ) -> Result<UseCaseError, UseCaseError> {
        let upcoming = match actor.user_id() {
            Some(user_id) => {
                self.employee_repository
                    .find_upcoming_by_user(actor.company_id(), user_id, today)
                    .await?
            }
            None => None,
        };
        Ok(
            upcoming.map_or(UseCaseError::NotFound("employee"), |employee| {
                not_admitted_yet(employee.admitted_on()).into()
            }),
        )
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: GetOwnEmployeeRequest,
    ) -> Result<GetOwnEmployeeResponse, UseCaseError> {
        let today = today();
        let Some(mut employee) =
            own_employee(actor, self.employee_repository.as_ref(), today).await?
        else {
            return Err(self.without_a_record(actor, today).await?);
        };
        if !actor.has("employee:read") {
            employee.change_notes(None)?;
        }
        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today,
        )
        .await?;
        Ok(GetOwnEmployeeResponse {
            data: employee,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, date, integration, member, user};

    fn usecase(world: &World) -> GetOwnEmployeeUseCase {
        GetOwnEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
        )
    }

    #[tokio::test]
    async fn the_linked_account_reads_its_own_record_without_any_permission() {
        let world = World::new();

        let response = usecase(&world)
            .handle(&world.jose_actor(), GetOwnEmployeeRequest)
            .await
            .unwrap();

        assert_eq!(response.data.id(), world.jose.id());
        assert_eq!(response.data.job_title(), "Operador de secador");
        assert_eq!(
            response.labels.partner_name(world.jose.partner_id()),
            Some("José da Silva")
        );
    }

    #[tokio::test]
    async fn the_notes_about_him_reach_him_only_when_he_reads_the_records() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.change_notes(Some("Turno da noite")).unwrap();
        });

        let own = usecase(&world)
            .handle(&world.jose_actor(), GetOwnEmployeeRequest)
            .await
            .unwrap();
        let reader = usecase(&world)
            .handle(
                &user(world.company_id, world.jose_user, &["employee:read"]),
                GetOwnEmployeeRequest,
            )
            .await
            .unwrap();

        assert_eq!(own.data.notes(), None);
        assert_eq!(reader.data.notes(), Some("Turno da noite"));
    }

    #[tokio::test]
    async fn a_member_an_integration_key_or_another_company_has_no_own_record() {
        let world = World::new();

        for actor in [
            member(world.company_id, &["employee:read"]),
            integration(world.company_id, &["employee:read"]),
            user(uuid::Uuid::now_v7(), world.jose_user, &[]),
        ] {
            assert!(matches!(
                usecase(&world).handle(&actor, GetOwnEmployeeRequest).await,
                Err(UseCaseError::NotFound("employee"))
            ));
        }
    }

    #[tokio::test]
    async fn a_terminated_employee_has_no_own_record() {
        let world = World::new();
        world.store.update_employee(world.jose.id(), |jose| {
            jose.terminate(Some(date("2025-01-31")), None).unwrap()
        });

        assert!(matches!(
            usecase(&world)
                .handle(&world.jose_actor(), GetOwnEmployeeRequest)
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn someone_admitted_on_a_later_date_learns_when_it_starts() {
        let world = World::new();
        let upcoming = crate::application::usecases::fixtures::today() + chrono::Duration::days(12);
        world.store.update_employee(world.jose.id(), |jose| {
            jose.change_admission(upcoming);
        });

        let refused = usecase(&world)
            .handle(&world.jose_actor(), GetOwnEmployeeRequest)
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule { code: "not_admitted_yet", message }))
                if message == format!("Seu ponto começa em {}.", upcoming.format("%d/%m/%Y"))
        ));
        assert!(matches!(
            usecase(&world)
                .handle(
                    &user(uuid::Uuid::now_v7(), world.jose_user, &[]),
                    GetOwnEmployeeRequest
                )
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }
}
