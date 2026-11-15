use std::sync::Arc;

use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::{
    EMPLOYEE_READ, PAYROLL_READ, PAYROLL_SUMMARY_READ, require_any,
};
use crate::enterprise::entities::cost_center::CostCenter;

pub struct ListCostCentersRequest;

pub struct ListCostCentersResponse {
    pub data: Vec<CostCenter>,
}

pub struct ListCostCentersUseCase {
    cost_center_repository: Arc<dyn CostCenterRepository>,
}

impl ListCostCentersUseCase {
    pub fn new(cost_center_repository: Arc<dyn CostCenterRepository>) -> Self {
        Self {
            cost_center_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        _request: ListCostCentersRequest,
    ) -> Result<ListCostCentersResponse, UseCaseError> {
        require_any(actor, &[PAYROLL_SUMMARY_READ, PAYROLL_READ, EMPLOYEE_READ])?;

        let data = self.cost_center_repository.list(actor.company_id()).await?;
        Ok(ListCostCentersResponse { data })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, forbidden, member};

    #[tokio::test]
    async fn lists_the_company_centers_for_any_of_the_three_permissions() {
        let world = World::farm();
        world
            .store
            .put_cost_center(CostCenter::administrative(world.company_id, Utc::now()));
        world
            .store
            .put_cost_center(CostCenter::administrative(Uuid::now_v7(), Utc::now()));
        let usecase = ListCostCentersUseCase::new(world.store.clone());

        for permission in ["payroll_summary:read", "payroll:read", "employee:read"] {
            let response = usecase
                .handle(
                    &member(world.company_id, &[permission]),
                    ListCostCentersRequest,
                )
                .await
                .unwrap();
            assert_eq!(response.data.len(), 1);
        }
        assert_eq!(
            forbidden(
                usecase
                    .handle(
                        &member(world.company_id, &["title:read"]),
                        ListCostCentersRequest
                    )
                    .await
                    .map(|response| response.data)
            ),
            "payroll_summary:read"
        );
    }
}
