use chrono::Utc;
use shared_kernel::{Actor, UseCaseError};
use uuid::Uuid;

use super::{HarvestRecordDeps, HarvestRecordDetails, record_action};

pub struct RemoveHarvestRecordRequest {
    pub id: Uuid,
}

pub struct RemoveHarvestRecordResponse {
    pub data: HarvestRecordDetails,
}

pub struct RemoveHarvestRecordUseCase {
    deps: HarvestRecordDeps,
}

impl RemoveHarvestRecordUseCase {
    pub fn new(deps: HarvestRecordDeps) -> Self {
        Self { deps }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: RemoveHarvestRecordRequest,
    ) -> Result<RemoveHarvestRecordResponse, UseCaseError> {
        actor.require("field_harvest:delete")?;

        let before = self.deps.active(actor, request.id).await?;
        let mut record = before.clone();
        record.remove(Utc::now());

        let action = record_action(actor, "remove", Some(&before), Some(&record));
        self.deps.harvest_records.save(&record, &action).await?;

        Ok(RemoveHarvestRecordResponse {
            data: self.deps.one(actor.company_id(), record).await?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::World;

    #[tokio::test]
    async fn a_removed_colheita_no_longer_counts_and_needs_field_harvest_delete() {
        let world = World::new();
        let field = world.field(None, "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let record = world.harvest_record(&planting, 1_000, 900);
        let usecase = RemoveHarvestRecordUseCase::new(world.harvest_record_deps());
        let request = || RemoveHarvestRecordRequest { id: record.id() };

        assert!(matches!(
            usecase
                .handle(&world.member(&["field_harvest:update"]), request())
                .await,
            Err(UseCaseError::Forbidden("field_harvest:delete"))
        ));
        assert!(matches!(
            usecase.handle(&world.stranger(), request()).await,
            Err(UseCaseError::NotFound("harvest_record"))
        ));
        let removed = usecase
            .handle(&world.member(&["field_harvest:delete"]), request())
            .await
            .unwrap()
            .data;

        assert!(removed.record.is_removed());
        assert!(
            world
                .store
                .harvest_record(record.id())
                .unwrap()
                .is_removed()
        );
        assert_eq!(
            world.store.actions()[0].action,
            "farming.harvest_record.remove"
        );
        assert!(matches!(
            usecase.handle(&world.owner(), request()).await,
            Err(UseCaseError::NotFound("harvest_record"))
        ));
    }
}
