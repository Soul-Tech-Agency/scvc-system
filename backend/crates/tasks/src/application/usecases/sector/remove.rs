use std::sync::Arc;

use chrono::Utc;
use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{PERSONAL_FIELDS, labels_of, sector_state};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::labels::{Labels, Lookups};
use crate::enterprise::entities::sector::Sector;

pub struct RemoveSectorRequest {
    pub id: Uuid,
}

pub struct RemoveSectorResponse {
    pub data: Sector,
    pub labels: Labels,
}

pub struct RemoveSectorUseCase {
    lookups: Lookups,
    unit_of_work: Arc<dyn UnitOfWork>,
}

impl RemoveSectorUseCase {
    pub fn new(lookups: Lookups, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        Self {
            lookups,
            unit_of_work,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveSectorRequest,
    ) -> Result<RemoveSectorResponse, UseCaseError> {
        actor.require("sector:delete")?;

        let before = self
            .lookups
            .sectors
            .find(actor.company_id(), request.id)
            .await?
            .filter(|sector| !sector.is_removed())
            .ok_or(UseCaseError::NotFound("sector"))?;
        let mut sector = before.clone();
        sector.remove(Utc::now());

        let action = ActionPerformed::new(actor, "tasks.sector.remove", "sector", sector.id())
            .before(sector_state(&before))
            .after(sector_state(&sector))
            .personal_fields(PERSONAL_FIELDS);
        self.unit_of_work
            .commit(Changes {
                sectors: vec![Stored::Changed(sector.clone())],
                actions: vec![action],
                ..Changes::default()
            })
            .await?;

        let labels = labels_of(
            &self.lookups,
            actor.company_id(),
            std::slice::from_ref(&sector),
        )
        .await?;
        Ok(RemoveSectorResponse {
            data: sector,
            labels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    fn usecase(world: &World) -> RemoveSectorUseCase {
        RemoveSectorUseCase::new(world.lookups(), world.store.clone())
    }

    #[tokio::test]
    async fn removes_the_sector_once() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        let response = usecase(&world)
            .handle(&world.owner(), RemoveSectorRequest { id: sector.id() })
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(&world.owner(), RemoveSectorRequest { id: sector.id() })
            .await;

        assert!(response.data.is_removed());
        assert!(world.store.sector(sector.id()).unwrap().is_removed());
        assert_eq!(world.store.actions()[0].action, "tasks.sector.remove");
        assert!(matches!(again, Err(UseCaseError::NotFound("sector"))));
    }

    #[tokio::test]
    async fn another_companys_sector_is_not_found_and_stays_as_it_was() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        let result = usecase(&world)
            .handle(&world.stranger(), RemoveSectorRequest { id: sector.id() })
            .await;

        assert!(matches!(result, Err(UseCaseError::NotFound("sector"))));
        assert!(!world.store.sector(sector.id()).unwrap().is_removed());
        assert!(world.store.actions().is_empty());
    }

    #[tokio::test]
    async fn the_audit_keeps_the_sector_before_and_after_with_what_to_look_at_as_personal() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[world.joao]);

        usecase(&world)
            .handle(&world.owner(), RemoveSectorRequest { id: sector.id() })
            .await
            .unwrap();

        let action = &world.store.actions()[0];
        assert_eq!(action.entity, "sector");
        assert_eq!(action.entity_id, sector.id());
        assert_eq!(
            action.before.as_ref().unwrap()["deleted_at"],
            serde_json::Value::Null
        );
        assert!(action.after.as_ref().unwrap()["deleted_at"].is_string());
        assert_eq!(action.personal_fields, ["/what_to_look_at"]);
        assert!(action.subject_ids.is_empty());
    }

    #[tokio::test]
    async fn needs_sector_delete() {
        let world = World::new();
        let area = world.area("Barracão");
        let sector = world.sector(&area, "Oficina", 7, &[]);

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.member(world.joao, &["sector:update"]),
                    RemoveSectorRequest { id: sector.id() }
                )
                .await,
            Err(UseCaseError::Forbidden("sector:delete"))
        ));
    }
}
