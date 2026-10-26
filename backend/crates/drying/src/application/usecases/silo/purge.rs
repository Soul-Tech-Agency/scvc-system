use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{in_use, silo_state};
use crate::application::repositories::traits::SiloRepository;
use crate::enterprise::entities::silo::Silo;

pub struct PurgeSiloRequest {
    pub id: Uuid,
}

pub struct PurgeSiloResponse {
    pub data: Silo,
}

pub struct PurgeSiloUseCase {
    silo_repository: Arc<dyn SiloRepository>,
}

impl PurgeSiloUseCase {
    pub fn new(silo_repository: Arc<dyn SiloRepository>) -> Self {
        Self { silo_repository }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeSiloRequest,
    ) -> Result<PurgeSiloResponse, UseCaseError> {
        actor.require_owner()?;

        let silo = self
            .silo_repository
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("silo"))?;
        let action = ActionPerformed::new(actor, "drying.silo.purge", "silo", silo.id())
            .before(silo_state(&silo));
        if !self.silo_repository.purge(&silo, &action).await? {
            return Err(in_use());
        }

        Ok(PurgeSiloResponse { data: silo })
    }
}

#[cfg(test)]
mod tests {
    use shared_kernel::DomainError;

    use super::*;
    use crate::application::usecases::fixtures::{World, at, member, owner};
    use crate::enterprise::entities::shift::{OpenShift, ReadingValues, Shift};
    use crate::enterprise::value_objects::shift_period::ShiftPeriod;

    #[tokio::test]
    async fn only_the_owner_purges_a_silo_no_reading_used() {
        let world = World::new();
        let (free, used) = (world.silo("Silo 1"), world.silo("Silo 2"));
        let mut shift = Shift::open(
            world.company_id,
            OpenShift {
                dryer_id: world.dryer("Secador 1"),
                date: "2026-03-15".parse().unwrap(),
                period: ShiftPeriod::Day,
                operator_user_id: Uuid::now_v7(),
                helper_name: None,
                product_id: None,
                notes: None,
            },
            "2026-03-15".parse().unwrap(),
        )
        .unwrap();
        let reading = shift
            .reading(
                Uuid::now_v7(),
                at("2026-03-15T07:00:00-03:00"),
                &ReadingValues {
                    silo_id: Some(used),
                    ..ReadingValues::default()
                },
                at("2026-04-01T00:00:00Z"),
            )
            .unwrap();
        shift.put_reading(reading);
        world.store.add_shift(shift);
        let usecase = PurgeSiloUseCase::new(world.store.clone());

        assert!(matches!(
            usecase
                .handle(
                    &member(world.company_id, &["dryer:delete"]),
                    PurgeSiloRequest { id: free }
                )
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase
                .handle(&owner(world.company_id), PurgeSiloRequest { id: used })
                .await,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "silo_in_use",
                ..
            }))
        ));
        usecase
            .handle(&owner(world.company_id), PurgeSiloRequest { id: free })
            .await
            .unwrap();
        assert!(world.store.silo(free).is_none());
        assert_eq!(world.store.actions()[0].action, "drying.silo.purge");
    }
}
