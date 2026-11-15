use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::{cost_center_json, name_taken};
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::{PAYROLL_UPDATE, require_write};
use crate::enterprise::entities::cost_center::CostCenter;

pub struct UpdateCostCenterRequest {
    pub id: Uuid,
    pub version: i64,
    pub name: String,
}

pub struct UpdateCostCenterResponse {
    pub data: CostCenter,
}

pub struct UpdateCostCenterUseCase {
    cost_center_repository: Arc<dyn CostCenterRepository>,
}

impl UpdateCostCenterUseCase {
    pub fn new(cost_center_repository: Arc<dyn CostCenterRepository>) -> Self {
        Self {
            cost_center_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: UpdateCostCenterRequest,
    ) -> Result<UpdateCostCenterResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let mut cost_center = self
            .cost_center_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("cost_center"))?;
        if cost_center.version() != request.version {
            return Err(RepositoryError::Conflict("payroll.cost_centers".to_string()).into());
        }
        let before = cost_center_json(&cost_center);
        cost_center.rename(&request.name)?;

        let action = ActionPerformed::new(
            actor,
            "payroll.cost_center.update",
            "cost_center",
            cost_center.id(),
        )
        .before(before)
        .after(cost_center_json(&cost_center));
        self.cost_center_repository
            .save(&cost_center, &action)
            .await
            .map_err(name_taken)?;
        cost_center.mark_saved();
        Ok(UpdateCostCenterResponse { data: cost_center })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, conflict_code, folha};
    use crate::enterprise::value_objects::kinds::CostCenterKind;

    #[tokio::test]
    async fn renames_a_center_unless_the_name_is_taken() {
        let world = World::farm();
        let administrative = CostCenter::administrative(world.company_id, Utc::now());
        let silo = CostCenter::new(
            world.company_id,
            CostCenterKind::Silo,
            "Silo 3",
            None,
            Utc::now(),
        )
        .unwrap();
        world.store.put_cost_center(administrative);
        world.store.put_cost_center(silo.clone());
        let usecase = UpdateCostCenterUseCase::new(world.store.clone());

        assert_eq!(
            conflict_code(
                usecase
                    .handle(
                        &folha(world.company_id),
                        UpdateCostCenterRequest {
                            id: silo.id(),
                            version: 1,
                            name: "ADMINISTRATIVO".to_string(),
                        },
                    )
                    .await
                    .map(|response| response.data)
            ),
            "cost_center_exists"
        );
        let response = usecase
            .handle(
                &folha(world.company_id),
                UpdateCostCenterRequest {
                    id: silo.id(),
                    version: 1,
                    name: "Silo pulmão".to_string(),
                },
            )
            .await
            .unwrap();
        assert_eq!(response.data.name().as_str(), "Silo pulmão");
        assert_eq!(response.data.version(), 2);
    }
}
