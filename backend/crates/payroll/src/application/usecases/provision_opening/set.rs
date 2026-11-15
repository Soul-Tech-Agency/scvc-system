use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::opening_json;
use super::save;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_CREATE, actor_id, require_write,
};
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::value_objects::competence::Competence;
use crate::enterprise::value_objects::kinds::OpeningKind;

pub struct SetProvisionOpeningRequest {
    pub employee_id: Uuid,
    pub kind: String,
    pub as_of: NaiveDate,
    pub amount: i64,
    pub document_id: Option<Uuid>,
}

pub struct SetProvisionOpeningResponse {
    pub data: ProvisionOpening,
    pub partner_id: Option<Uuid>,
}

pub struct SetProvisionOpeningUseCase {
    provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

impl SetProvisionOpeningUseCase {
    pub fn new(
        provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            provision_opening_repository,
            employee_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: SetProvisionOpeningRequest,
    ) -> Result<SetProvisionOpeningResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let company_id = actor.company_id();
        let employee = self
            .employee_directory
            .find_many(company_id, &[request.employee_id])
            .await?
            .into_iter()
            .next()
            .ok_or(UseCaseError::NotFound("employee"))?;
        let kind: OpeningKind = request.kind.parse()?;
        let opening = ProvisionOpening::new(
            company_id,
            employee.id,
            kind,
            Competence::new("as_of", request.as_of)?,
            request.amount,
            request.document_id,
            actor_id(actor),
            now(),
        )?;
        let partner_id = employee.partner_id;
        let action = |previous: Option<&ProvisionOpening>| {
            let action = ActionPerformed::new(
                actor,
                "payroll.provision_opening.set",
                "provision_opening",
                opening.id(),
            )
            .after(opening_json(&opening))
            .personal_fields(["/amount"])
            .subject_ids([partner_id])
            .read_permission(AUDIT_READ_PERMISSION);
            match previous {
                Some(previous) => action.before(opening_json(previous)),
                None => action,
            }
        };
        save(
            self.provision_opening_repository.as_ref(),
            &opening,
            &action,
        )
        .await?;
        Ok(SetProvisionOpeningResponse {
            data: opening,
            partner_id: Some(partner_id),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, folha, forbidden, member};
    use crate::application::usecases::provision_opening::list::{
        ListProvisionOpeningsRequest, ListProvisionOpeningsUseCase,
    };

    #[tokio::test]
    async fn a_new_opening_supersedes_the_previous_one_of_its_kind() {
        let mut world = World::farm();
        let employee_id = Uuid::now_v7();
        let partner_id = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .employee(world.company_id, employee_id, partner_id);
        let usecase = SetProvisionOpeningUseCase::new(world.store.clone(), world.directories());
        let request = |amount| SetProvisionOpeningRequest {
            employee_id,
            kind: "vacation_due".to_string(),
            as_of: "2026-10-01".parse().unwrap(),
            amount,
            document_id: None,
        };

        usecase
            .handle(&folha(world.company_id), request(250_000))
            .await
            .unwrap();
        usecase
            .handle(&folha(world.company_id), request(260_000))
            .await
            .unwrap();

        let live = ListProvisionOpeningsUseCase::new(world.store.clone(), world.directories())
            .handle(
                &member(world.company_id, &["payroll:read"]),
                ListProvisionOpeningsRequest {
                    employee_id: Some(employee_id),
                },
            )
            .await
            .unwrap();
        assert_eq!(live.data.len(), 1);
        assert_eq!(live.data[0].amount(), 260_000);
        assert_eq!(live.partners.get(&employee_id), Some(&partner_id));
        assert_eq!(world.store.openings.lock().unwrap().len(), 2);
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.before.as_ref().unwrap()["amount"], 250_000);
        assert_eq!(action.subject_ids, [partner_id]);
        assert_eq!(action.read_permission.as_deref(), Some("payroll:read"));
    }

    #[tokio::test]
    async fn refuses_an_unknown_employee_and_a_member_without_folha() {
        let world = World::farm();
        let usecase = SetProvisionOpeningUseCase::new(world.store.clone(), world.directories());
        let request = || SetProvisionOpeningRequest {
            employee_id: Uuid::now_v7(),
            kind: "thirteenth_proportional".to_string(),
            as_of: "2026-10-01".parse().unwrap(),
            amount: 100,
            document_id: None,
        };

        assert!(matches!(
            usecase.handle(&folha(world.company_id), request()).await,
            Err(UseCaseError::NotFound("employee"))
        ));
        assert_eq!(
            forbidden(
                usecase
                    .handle(&member(world.company_id, &["payroll:create"]), request())
                    .await
                    .map(|response| response.data)
            ),
            "payroll:read"
        );
    }
}
