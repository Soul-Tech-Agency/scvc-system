use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::remove::HAS_RECORDS_MESSAGE;
use super::{EmployeeLabels, PERSONAL_FIELDS, employee_json};
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::repositories::traits::salary_ledger_repository::SalaryLedgerRepository;
use crate::application::repositories::traits::time_punch_repository::TimePunchRepository;
use crate::application::usecases::{rule, subjects, today};
use crate::enterprise::entities::employee::Employee;

pub const HAS_SALARY_LAUNCHES_MESSAGE: &str =
    "Remova o funcionário antes: isso cancela os salários lançados ainda não pagos.";

pub struct PurgeEmployeeRequest {
    pub id: Uuid,
}

pub struct PurgeEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
}

pub struct PurgeEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    time_punch_repository: Arc<dyn TimePunchRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    ledger: Arc<dyn SalaryLedgerRepository>,
}

impl PurgeEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        time_punch_repository: Arc<dyn TimePunchRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        ledger: Arc<dyn SalaryLedgerRepository>,
    ) -> Self {
        Self {
            employee_repository,
            time_punch_repository,
            partner_directory,
            membership_directory,
            ledger,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeEmployeeRequest,
    ) -> Result<PurgeEmployeeResponse, UseCaseError> {
        actor.require_owner()?;

        let employee = self
            .employee_repository
            .find_any(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        if self
            .time_punch_repository
            .has_punches(actor.company_id(), employee.id())
            .await?
        {
            return Err(rule("employee_has_records", HAS_RECORDS_MESSAGE));
        }
        let ledger = self
            .ledger
            .summary(actor.company_id(), employee.id())
            .await?;
        if ledger.blocking > 0 {
            return Err(rule(
                "employee_has_salary_launches",
                HAS_SALARY_LAUNCHES_MESSAGE,
            ));
        }

        let mut action =
            ActionPerformed::new(actor, "staff.employee.purge", "employee", employee.id())
                .before(employee_json(&employee))
                .personal_fields(PERSONAL_FIELDS)
                .subject_ids(subjects(&employee));
        if ledger.rows > 0 {
            action = action.after(serde_json::json!({ "salary_launches": ledger.rows }));
        }
        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today(),
        )
        .await?
        .for_actor(actor);
        self.employee_repository.purge(&employee, &action).await?;

        Ok(PurgeEmployeeResponse {
            data: employee,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{
        World, at, days_ago, integration, member, owner, rule_code,
    };

    fn usecase(world: &World) -> PurgeEmployeeUseCase {
        PurgeEmployeeUseCase::new(
            world.store.clone(),
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            world.store.clone(),
        )
    }

    #[tokio::test]
    async fn an_owner_purges_an_employee_without_punches_even_removed() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());

        let response = usecase(&world)
            .handle(
                &owner(world.company_id),
                PurgeEmployeeRequest {
                    id: world.maria.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), world.maria.id());
        assert!(world.store.employee(world.maria.id()).is_none());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.purge");
        assert!(action.after.is_none());
    }

    #[tokio::test]
    async fn an_employee_with_punches_is_not_purged() {
        let world = World::new();
        world.punch(&world.jose, at(days_ago(1), "07:58"));

        assert_eq!(
            rule_code(
                usecase(&world)
                    .handle(
                        &owner(world.company_id),
                        PurgeEmployeeRequest {
                            id: world.jose.id()
                        }
                    )
                    .await
            ),
            "employee_has_records"
        );
    }

    #[tokio::test]
    async fn only_an_owner_purges() {
        let world = World::new();

        for actor in [
            member(world.company_id, crate::PERMISSIONS),
            integration(world.company_id, crate::PERMISSIONS),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(
                        &actor,
                        PurgeEmployeeRequest {
                            id: world.maria.id()
                        }
                    )
                    .await,
                Err(UseCaseError::Forbidden("owner"))
            ));
        }
    }

    #[tokio::test]
    async fn the_audit_keeps_only_the_employee_before_with_the_personal_texts() {
        let world = World::new();

        usecase(&world)
            .handle(
                &owner(world.company_id),
                PurgeEmployeeRequest {
                    id: world.jose.id(),
                },
            )
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.action, "staff.employee.purge");
        assert_eq!(action.entity_id, world.jose.id());
        assert_eq!(
            action.before.as_ref().unwrap()["job_title"],
            "Operador de secador"
        );
        assert!(action.after.is_none());
        assert_eq!(action.personal_fields, ["/job_title", "/notes"]);
        assert!(action.subject_ids.contains(&world.jose.partner_id()));
        assert!(action.subject_ids.contains(&world.jose_user));
    }

    #[tokio::test]
    async fn another_companys_employee_is_not_found() {
        let world = World::new();

        let result = usecase(&world)
            .handle(
                &owner(Uuid::now_v7()),
                PurgeEmployeeRequest {
                    id: world.jose.id(),
                },
            )
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("employee"))));
        assert!(world.store.employee(world.jose.id()).is_some());
    }
}
