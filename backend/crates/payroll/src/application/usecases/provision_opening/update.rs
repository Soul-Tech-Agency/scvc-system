use std::sync::Arc;

use chrono::NaiveDate;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError, now};
use uuid::Uuid;

use super::{opening_json, save};
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::provision_opening_repository::ProvisionOpeningRepository;
use crate::application::usecases::{
    AUDIT_READ_PERMISSION, PAYROLL_UPDATE, actor_id, require_write,
};
use crate::enterprise::entities::provision_opening::ProvisionOpening;
use crate::enterprise::value_objects::competence::Competence;

pub struct UpdateProvisionOpeningRequest {
    pub id: Uuid,
    pub as_of: Option<NaiveDate>,
    pub amount: Option<i64>,
    pub document_id: Option<Option<Uuid>>,
}

pub struct UpdateProvisionOpeningResponse {
    pub data: ProvisionOpening,
    pub partner_id: Option<Uuid>,
}

pub struct UpdateProvisionOpeningUseCase {
    provision_opening_repository: Arc<dyn ProvisionOpeningRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

impl UpdateProvisionOpeningUseCase {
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
        request: UpdateProvisionOpeningRequest,
    ) -> Result<UpdateProvisionOpeningResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let company_id = actor.company_id();
        let current = self
            .provision_opening_repository
            .find(company_id, request.id)
            .await?
            .filter(|opening| opening.superseded_at().is_none())
            .ok_or(UseCaseError::NotFound("provision_opening"))?;
        let as_of = match request.as_of {
            Some(date) => Competence::new("as_of", date)?,
            None => current.as_of(),
        };
        let opening = ProvisionOpening::new(
            company_id,
            current.employee_id(),
            current.kind(),
            as_of,
            request.amount.unwrap_or(current.amount()),
            request.document_id.unwrap_or(current.document_id()),
            actor_id(actor),
            now(),
        )?;
        let subjects: Vec<Uuid> = self
            .employee_directory
            .find_many(company_id, &[current.employee_id()])
            .await?
            .into_iter()
            .map(|employee| employee.partner_id)
            .collect();
        let action = |previous: Option<&ProvisionOpening>| {
            let action = ActionPerformed::new(
                actor,
                "payroll.provision_opening.set",
                "provision_opening",
                opening.id(),
            )
            .after(opening_json(&opening))
            .personal_fields(["/amount"])
            .subject_ids(subjects.clone())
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
        Ok(UpdateProvisionOpeningResponse {
            partner_id: subjects.first().copied(),
            data: opening,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, folha, forbidden, member};
    use crate::application::usecases::provision_opening::set::{
        SetProvisionOpeningRequest, SetProvisionOpeningUseCase,
    };

    #[tokio::test]
    async fn patching_an_opening_supersedes_it_with_the_changed_fields() {
        let mut world = World::farm();
        let employee_id = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .employee(world.company_id, employee_id, Uuid::now_v7());
        let created = SetProvisionOpeningUseCase::new(world.store.clone(), world.directories())
            .handle(
                &folha(world.company_id),
                SetProvisionOpeningRequest {
                    employee_id,
                    kind: "vacation_proportional".to_string(),
                    as_of: "2026-11-01".parse().unwrap(),
                    amount: 100_000,
                    document_id: None,
                },
            )
            .await
            .unwrap()
            .data;
        let usecase = UpdateProvisionOpeningUseCase::new(world.store.clone(), world.directories());

        let updated = usecase
            .handle(
                &folha(world.company_id),
                UpdateProvisionOpeningRequest {
                    id: created.id(),
                    as_of: None,
                    amount: Some(110_000),
                    document_id: None,
                },
            )
            .await
            .unwrap();

        assert_eq!(updated.data.amount(), 110_000);
        assert_eq!(updated.data.as_of(), created.as_of());
        assert_eq!(updated.data.kind(), created.kind());
        assert!(matches!(
            usecase
                .handle(
                    &folha(world.company_id),
                    UpdateProvisionOpeningRequest {
                        id: created.id(),
                        as_of: None,
                        amount: Some(1),
                        document_id: None,
                    },
                )
                .await,
            Err(UseCaseError::NotFound("provision_opening"))
        ));
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["payroll:read", "payroll:create"]),
                        UpdateProvisionOpeningRequest {
                            id: updated.data.id(),
                            as_of: None,
                            amount: Some(1),
                            document_id: None,
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll:update"
        );
        let action = world.store.actions().pop().unwrap();
        assert_eq!(action.before.unwrap()["amount"], 100_000);
    }
}
