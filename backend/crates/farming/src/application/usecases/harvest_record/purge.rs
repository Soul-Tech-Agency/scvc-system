use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, HarvestRecordDetails, record_action};

pub struct PurgeHarvestRecordRequest {
    pub id: Uuid,
}

pub struct PurgeHarvestRecordResponse {
    pub data: HarvestRecordDetails,
}

pub struct PurgeHarvestRecordUseCase {
    deps: HarvestRecordDeps,
}

impl PurgeHarvestRecordUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeHarvestRecordRequest,
    ) -> Result<PurgeHarvestRecordResponse, UseCaseError> {
        actor.require_owner()?;

        let record = self
            .deps
            .harvest_records
            .find(actor.company_id(), request.id)
            .await?
            .ok_or(UseCaseError::NotFound("harvest_record"))?;

        let details = self.deps.one(actor.company_id(), record.clone()).await?;
        let action = record_action(actor, "purge", Some(&record), None);
        self.deps.harvest_records.purge(&record, &action).await?;

        Ok(PurgeHarvestRecordResponse { data: details })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn only_the_owner_purges_a_colheita_for_good() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let record = world.harvest_record(&planting, 1_000, 900);
        let usecase = PurgeHarvestRecordUseCase::new(world.harvest_record_deps());
        let request = || PurgeHarvestRecordRequest { id: record.id() };

        assert!(matches!(
            usecase
                .handle(&world.member(&["field_harvest:delete"]), request())
                .await,
            Err(UseCaseError::Forbidden("owner"))
        ));
        assert!(matches!(
            usecase.handle(&world.stranger(), request()).await,
            Err(UseCaseError::NotFound("harvest_record"))
        ));
        let purged = usecase
            .handle(&world.owner(), request())
            .await
            .unwrap()
            .data;

        assert_eq!(purged.record, record);
        assert!(world.store.harvest_record(record.id()).is_none());
        let action = &world.store.actions()[0];
        assert_eq!(action.action, "farming.harvest_record.purge");
        assert!(action.after.is_none());
    }
}
