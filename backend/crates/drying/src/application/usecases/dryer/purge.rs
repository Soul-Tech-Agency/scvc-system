use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{dryer_state, in_use};
use crate::application::repositories::traits::DryerRepository;
use crate::enterprise::entities::dryer::Dryer;

pub struct PurgeDryerRequest {
    pub id: Uuid,
}

pub struct PurgeDryerResponse {
    pub data: Dryer,
}

pub struct PurgeDryerUseCase {
    dryer_repository: Arc<dyn DryerRepository>,
}

impl PurgeDryerUseCase {
    pub fn new(dryer_repository: Arc<dyn DryerRepository>) -> Self {
        Self { dryer_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeDryerRequest,
    ) -> Result<PurgeDryerResponse, UseCaseError> {
        actor.require_owner()?;

        let dryer = self
            .dryer_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("dryer"))?;
        let action = ActionPerformed::new(actor, "drying.dryer.purge", "dryer", dryer.id())
            .before(dryer_state(&dryer));
        if !self.dryer_repository.purge(&dryer, &action).await? {
            return Err(in_use());
        }

        Ok(PurgeDryerResponse { data: dryer })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, member, owner};
    use crate::enterprise::entities::shift::{OpenShift, Shift};
    use crate::enterprise::value_objects::shift_period::ShiftPeriod;

    #[tokio::test]
    async fn only_the_owner_purges_a_dryer_no_shift_used() {
        let world = World::new();
        let (free, used) = (world.dryer("Secador 1"), world.dryer("Secador 2"));
        world.store.add_shift(
            Shift::open(
                world.company_id,
                OpenShift {
                    dryer_id: used,
                    date: "2026-03-15".parse().unwrap(),
                    period: ShiftPeriod::Day,
                    operator_user_id: Uuid::now_v7(),
                    helper_name: None,
                    product_id: None,
                    notes: None,
                },
                "2026-03-15".parse().unwrap(),
            )
            .unwrap(),
        );
        let usecase = PurgeDryerUseCase::new(world.store.clone());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["dryer:delete"]),
                    PurgeDryerRequest { id: free }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(&owner(world.company_id), PurgeDryerRequest { id: used })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "dryer_in_use",
                ..
            }))
        ));
        usecase
            .handle(&owner(world.company_id), PurgeDryerRequest { id: free })
            .await
            .unwrap();
        assert!(world.store.dryer(free).is_none());
        assert_eq!(world.store.actions()[0].action, "drying.dryer.purge");
    }
}
