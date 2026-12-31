use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, UseCaseError, now};
use uuid::Uuid;

use super::cost_center_json;
use crate::application::ports::employee_directory::EmployeeDirectory;
use crate::application::repositories::traits::cost_center_repository::CostCenterRepository;
use crate::application::usecases::{PAYROLL_UPDATE, require_write};
use crate::enterprise::entities::cost_center::CostCenter;

pub struct RemoveCostCenterRequest {
    pub id: Uuid,
}

pub struct RemoveCostCenterResponse {
    pub data: CostCenter,
}

pub struct RemoveCostCenterUseCase {
    cost_center_repository: Arc<dyn CostCenterRepository>,
    employee_directory: Arc<dyn EmployeeDirectory>,
}

fn rule(code: &'static str, message: &str) -> UseCaseError {
    DomainError::Rule {
        code,
        message: message.to_string(),
    }
    .into()
}

impl RemoveCostCenterUseCase {
    pub fn new(
        cost_center_repository: Arc<dyn CostCenterRepository>,
        employee_directory: Arc<dyn EmployeeDirectory>,
    ) -> Self {
        Self {
            cost_center_repository,
            employee_directory,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveCostCenterRequest,
    ) -> Result<RemoveCostCenterResponse, UseCaseError> {
        require_write(actor, PAYROLL_UPDATE)?;

        let company_id = actor.company_id();
        let mut cost_center = self
            .cost_center_repository
            .find(company_id, request.id)
            .await?
            .ok_or(UseCaseError::NotFound("cost_center"))?;
        if cost_center.system_key().is_some() {
            return Err(rule(
                "cost_center_system",
                "O Administrativo não pode ser removido.",
            ));
        }
        let in_use = self
            .employee_directory
            .count_with_cost_center(company_id, cost_center.id())
            .await?
            > 0
            || self
                .cost_center_repository
                .in_use_from(company_id, cost_center.id(), now())
                .await?;
        if in_use {
            return Err(rule(
                "cost_center_in_use",
                "Há funcionários neste centro de custo. Troque o centro deles antes.",
            ));
        }
        let before = cost_center_json(&cost_center);
        let at = now();
        cost_center.remove(at);
        let action = ActionPerformed::new(
            actor,
            "payroll.cost_center.remove",
            "cost_center",
            cost_center.id(),
        )
        .before(before);
        self.cost_center_repository
            .remove(&cost_center, &action)
            .await?;
        Ok(RemoveCostCenterResponse { data: cost_center })
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::application::usecases::fixtures::{World, folha, rule_code};
    use crate::enterprise::value_objects::kinds::CostCenterKind;

    #[tokio::test]
    async fn removes_an_unused_center_but_never_administrativo_or_one_in_use() {
        let mut world = World::farm();
        let administrative = CostCenter::administrative(world.company_id, Utc::now());
        let silo = CostCenter::new(
            world.company_id,
            CostCenterKind::Silo,
            "Silo 3",
            None,
            Utc::now(),
        )
        .unwrap();
        let machine = CostCenter::new(
            world.company_id,
            CostCenterKind::Machine,
            "Trator",
            None,
            Utc::now(),
        )
        .unwrap();
        for center in [&administrative, &silo, &machine] {
            world.store.put_cost_center(center.clone());
        }
        world.directories =
            world
                .directories
                .clone()
                .cost_center_uses(world.company_id, machine.id(), 2);
        let usecase = RemoveCostCenterUseCase::new(world.store.clone(), world.directories());
        let actor = folha(world.company_id);

        assert_eq!(
            rule_code(
                usecase
                    .handle(
                        &actor,
                        RemoveCostCenterRequest {
                            id: administrative.id()
                        }
                    )
                    .await
                    .map(|response| response.data)
            ),
            "cost_center_system"
        );
        assert_eq!(
            rule_code(
                usecase
                    .handle(&actor, RemoveCostCenterRequest { id: machine.id() })
                    .await
                    .map(|response| response.data)
            ),
            "cost_center_in_use"
        );
        let removed = usecase
            .handle(&actor, RemoveCostCenterRequest { id: silo.id() })
            .await
            .unwrap();
        assert!(removed.data.deleted_at().is_some());
        assert!(matches!(
            usecase
                .handle(&actor, RemoveCostCenterRequest { id: silo.id() })
                .await,
            Err(UseCaseError::NotFound("cost_center"))
        ));
        assert_eq!(world.store.action_names(), ["payroll.cost_center.remove"]);
    }
}
