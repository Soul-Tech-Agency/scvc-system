use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::EmployeeLabels;
use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::ports::membership_directory::MembershipDirectory;
use crate::application::ports::partner_directory::PartnerDirectory;
use crate::application::repositories::traits::employee_repository::EmployeeRepository;
use crate::application::usecases::{require_or_hide, today};
use crate::enterprise::entities::employee::Employee;

pub struct GetEmployeeRequest {
    pub id: Uuid,
}

pub struct GetEmployeeResponse {
    pub data: Employee,
    pub labels: EmployeeLabels,
}

pub struct GetEmployeeUseCase {
    employee_repository: Arc<dyn EmployeeRepository>,
    partner_directory: Arc<dyn PartnerDirectory>,
    membership_directory: Arc<dyn MembershipDirectory>,
    finance_directory: Arc<dyn FinanceDirectory>,
}

impl GetEmployeeUseCase {
    pub fn new(
        employee_repository: Arc<dyn EmployeeRepository>,
        partner_directory: Arc<dyn PartnerDirectory>,
        membership_directory: Arc<dyn MembershipDirectory>,
        finance_directory: Arc<dyn FinanceDirectory>,
    ) -> Self {
        Self {
            employee_repository,
            partner_directory,
            membership_directory,
            finance_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetEmployeeRequest,
    ) -> Result<GetEmployeeResponse, UseCaseError> {
        let today = today();
        require_or_hide(
            actor,
            "employee:read",
            self.employee_repository.as_ref(),
            today,
        )
        .await?;

        let employee = self
            .employee_repository
            .find_by_id(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("employee"))?;
        let labels = EmployeeLabels::load(
            self.employee_repository.as_ref(),
            self.partner_directory.as_ref(),
            self.membership_directory.as_ref(),
            actor.company_id(),
            &[&employee],
            today,
        )
        .await?
        .with_salary(self.finance_directory.as_ref(), actor, &[&employee])
        .await?;
        Ok(GetEmployeeResponse {
            data: employee,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use shared_kernel::value_objects::PartnerType;

    fn usecase(world: &World) -> GetEmployeeUseCase {
        GetEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(world.partners()),
            Arc::new(world.memberships()),
            Arc::new(world.finance()),
        )
    }

    #[tokio::test]
    async fn answers_the_employee_with_the_partner_and_the_account() {
        let world = World::new();

        let response = usecase(&world)
            .handle(
                &member(world.company_id, &["employee:read"]),
                GetEmployeeRequest {
                    id: world.jose.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(response.data.id(), world.jose.id());
        assert_eq!(
            response.labels.partner_name(world.jose.partner_id()),
            Some("José da Silva")
        );
        assert_eq!(
            response.labels.partner_document(world.jose.partner_id()),
            Some("52998224725")
        );
        assert_eq!(
            response.labels.user_phone(world.jose_user),
            Some("14999999999")
        );
    }

    #[tokio::test]
    async fn a_partner_without_document_reads_with_no_partner_document() {
        let world = World::new();
        let partners = world.partners().without_document(
            world.company_id,
            world.jose.partner_id(),
            "José da Silva",
            &[PartnerType::Employee],
        );
        let usecase = GetEmployeeUseCase::new(
            world.store.clone(),
            Arc::new(partners),
            Arc::new(world.memberships()),
            Arc::new(world.finance()),
        );

        let response = usecase
            .handle(
                &member(world.company_id, &["employee:read"]),
                GetEmployeeRequest {
                    id: world.jose.id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            response.labels.partner_name(world.jose.partner_id()),
            Some("José da Silva")
        );
        assert_eq!(
            response.labels.partner_document(world.jose.partner_id()),
            None
        );
    }

    #[tokio::test]
    async fn a_removed_employee_or_another_companys_is_not_found() {
        let world = World::new();
        world
            .store
            .update_employee(world.maria.id(), |maria| maria.remove());

        for (actor, id) in [
            (owner(world.company_id), world.maria.id()),
            (owner(Uuid::now_v7()), world.jose.id()),
        ] {
            assert!(matches!(
                usecase(&world)
                    .handle(&actor, GetEmployeeRequest { id })
                    .await,
                Err(UseCaseError::NotFound("employee"))
            ));
        }
    }

    #[tokio::test]
    async fn an_employee_asking_for_another_by_id_is_told_not_found() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.jose_actor(),
                    GetEmployeeRequest {
                        id: world.maria.id()
                    }
                )
                .await,
            Err(UseCaseError::NotFound("employee"))
        ));
    }

    #[tokio::test]
    async fn a_member_without_employee_read_is_forbidden() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &member(world.company_id, &["employee:update"]),
                    GetEmployeeRequest {
                        id: world.jose.id()
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("employee:read"))
        ));
    }
}
