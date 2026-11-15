use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError, now};
use uuid::Uuid;

use super::{cost_center_json, name_taken};
use crate::application::ports::farming_directory::FarmingDirectory;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::{PAYROLL_CREATE, require_write};
use crate::enterprise::entities::cost_center::CostCenter;
use crate::enterprise::value_objects::kinds::CostCenterKind;

pub struct RegisterCostCenterRequest {
    pub kind: String,
    pub name: Option<String>,
    pub field_id: Option<Uuid>,
}

pub struct RegisterCostCenterResponse {
    pub data: CostCenter,
}

pub struct RegisterCostCenterUseCase {
    cost_center_repository: Arc<dyn CostCenterRepository>,
    farming_directory: Arc<dyn FarmingDirectory>,
}

impl RegisterCostCenterUseCase {
    pub fn new(
        cost_center_repository: Arc<dyn CostCenterRepository>,
        farming_directory: Arc<dyn FarmingDirectory>,
    ) -> Self {
        Self {
            cost_center_repository,
            farming_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RegisterCostCenterRequest,
    ) -> Result<RegisterCostCenterResponse, UseCaseError> {
        require_write(actor, PAYROLL_CREATE)?;

        let kind: CostCenterKind = request.kind.parse()?;
        let name = match (kind, request.field_id) {
            (CostCenterKind::Field, Some(field_id)) => {
                self.farming_directory
                    .find_field(actor.company_id(), field_id)
                    .await?
                    .ok_or(UseCaseError::NotFound("field"))?
                    .name
            }
            (_, _) => request.name.clone().unwrap_or_default(),
        };
        if kind != CostCenterKind::Field && request.field_id.is_some() {
            return Err(DomainError::Invalid {
                field: "field_id",
                message: "Só um centro de custo de talhão aponta para um talhão.".to_string(),
            }
            .into());
        }
        let cost_center =
            CostCenter::new(actor.company_id(), kind, &name, request.field_id, now())?;

        let action = ActionPerformed::new(
            actor,
            "payroll.cost_center.create",
            "cost_center",
            cost_center.id(),
        )
        .after(cost_center_json(&cost_center));
        self.cost_center_repository
            .register(&cost_center, &action)
            .await
            .map_err(name_taken)?;
        Ok(RegisterCostCenterResponse { data: cost_center })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, conflict_code, folha, invalid_field};

    fn request(kind: &str, name: &str, field_id: Option<Uuid>) -> RegisterCostCenterRequest {
        RegisterCostCenterRequest {
            kind: kind.to_string(),
            name: Some(name.to_string()),
            field_id,
        }
    }

    #[tokio::test]
    async fn a_name_that_differs_only_in_case_spaces_or_accents_already_exists() {
        let world = World::farm();
        let usecase = RegisterCostCenterUseCase::new(world.store.clone(), world.directories());

        usecase
            .handle(&folha(world.company_id), request("silo", "Silo 3", None))
            .await
            .unwrap();

        assert_eq!(
            conflict_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        request("machine", " SÍLO  3 ", None)
                    )
                    .await
                    .map(|response| response.data)
            ),
            "cost_center_exists"
        );
        assert_eq!(world.store.action_names(), ["payroll.cost_center.create"]);
    }

    #[tokio::test]
    async fn a_field_center_copies_the_talhao_name_through_the_port() {
        let mut world = World::farm();
        let field_id = Uuid::now_v7();
        world.directories =
            world
                .directories
                .clone()
                .field(world.company_id, field_id, "Talhão Açude");
        let usecase = RegisterCostCenterUseCase::new(world.store.clone(), world.directories());

        let response = usecase
            .handle(
                &folha(world.company_id),
                request("field", "ignored", Some(field_id)),
            )
            .await
            .unwrap();

        assert_eq!(response.data.name().as_str(), "Talhão Açude");
        assert_eq!(response.data.field_id(), Some(field_id));
        assert!(matches!(
            usecase
                .handle(
                    &folha(world.company_id),
                    request("field", "", Some(Uuid::now_v7()))
                )
                .await,
            Err(UseCaseError::NotFound("field"))
        ));
        assert_eq!(
            invalid_field(
                usecase
                    .handle(
                        &folha(world.company_id),
                        request("silo", "Silo 9", Some(field_id))
                    )
                    .await
                    .map(|response| response.data)
            ),
            "field_id"
        );
        assert_eq!(
            invalid_field(
                usecase
                    .handle(&folha(world.company_id), request("field", "Talhão", None))
                    .await
                    .map(|response| response.data)
            ),
            "field_id"
        );
    }
}
