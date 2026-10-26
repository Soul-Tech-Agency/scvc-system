use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::labels_of;
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::sector::Sector;

pub struct GetSectorRequest {
    pub id: Uuid,
}

pub struct GetSectorResponse {
    pub data: Sector,
    pub labels: Labels,
}

pub struct GetSectorUseCase {
    lookups: Lookups,
}

impl GetSectorUseCase {
    pub fn new(lookups: Lookups) -> Self {
        Self { lookups }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: GetSectorRequest,
    ) -> Result<GetSectorResponse, UseCaseError> {
        actor.caller().require_user()?;
        let sector = self
            .lookups
            .sectors
            .find(actor.company_id(), request.id)
            .await?
            .filter(|sector| !sector.is_removed())
            .ok_or(UseCaseError::NotFound("sector"))?;

        let labels = labels_of(
            &self.lookups,
            actor.company_id(),
            std::slice::from_ref(&sector),
        )
        .await?;
        Ok(GetSectorResponse {
            data: sector,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn any_member_gets_a_sector_with_its_caretakers_named() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.pedro]);
        world.members.leave(world.company_id, world.pedro);

        let response = GetSectorUseCase::new(world.lookups())
            .handle(
                &world.member(world.joao, &[]),
                GetSectorRequest { id: sector.id() },
            )
            .await
            .unwrap();

        assert_eq!(response.data, sector);
        let pedro = response.labels.person(world.pedro);
        assert_eq!(pedro.name.as_deref(), Some("Pedro"));
        assert!(!pedro.member);
    }

    #[tokio::test]
    async fn another_companys_sector_is_not_found() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        assert!(matches!(
            GetSectorUseCase::new(world.lookups())
                .handle(&world.stranger(), GetSectorRequest { id: sector.id() })
                .await,
            Err(UseCaseError::NotFound("sector"))
        ));
    }
}
