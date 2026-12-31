use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::company_data_repository::{
    CompanyDataCounts, CompanyDataRepository,
};
use crate::application::usecases::require_system;

pub struct PurgeCompanyDataRequest {
    pub inbox: InboxEntry,
}

pub struct PurgeCompanyDataResponse {
    pub data: Option<CompanyDataCounts>,
}

pub struct PurgeCompanyDataUseCase {
    company_data_repository: Arc<dyn CompanyDataRepository>,
}

impl PurgeCompanyDataUseCase {
    pub fn new(company_data_repository: Arc<dyn CompanyDataRepository>) -> Self {
        Self {
            company_data_repository,
        }
    }

    pub async fn handle(
        &self,
        actor: &Actor,
        request: PurgeCompanyDataRequest,
    ) -> Result<PurgeCompanyDataResponse, UseCaseError> {
        require_system(actor)?;

        let counts = self
            .company_data_repository
            .count(actor.company_id())
            .await?;
        if counts.is_empty() {
            self.company_data_repository
                .record_inbox(&request.inbox)
                .await?;
            return Ok(PurgeCompanyDataResponse { data: None });
        }

        let action = ActionPerformed::new(
            actor,
            "farming.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({
            "properties": counts.properties,
            "fields": counts.fields,
            "machines": counts.machines,
            "plantings": counts.plantings,
            "applications": counts.applications,
            "harvest_records": counts.harvest_records,
            "write_idempotency": counts.write_idempotency,
        }));
        let purged = self
            .company_data_repository
            .purge(actor.company_id(), &action, &request.inbox)
            .await?;

        Ok(PurgeCompanyDataResponse {
            data: purged.then_some(counts),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, system};

    fn usecase(world: &World) -> PurgeCompanyDataUseCase {
        PurgeCompanyDataUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn purges_the_companys_properties_fields_and_plantings_once() {
        let world = World::new();
        let property = world.property("Paraúna");
        let field = world.field(Some(&property), "Talhão A", 10_000);
        let planting = world.planting(&field, &world.soybean());
        let record = world.harvest_record(&planting, 1_000, 900);
        let machine = world.machine("Trator azul");
        let other = World::new();
        let kept = other.field(None, "Outro", 10_000);
        world.store.add_field(kept.clone());
        let entry = inbox("farming.CompanyPurged");

        let first = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase(&world)
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(
            first.data,
            Some(CompanyDataCounts {
                properties: 1,
                fields: 1,
                machines: 1,
                plantings: 1,
                applications: 0,
                harvest_records: 1,
                write_idempotency: 0,
            })
        );
        assert_eq!(again.data, None);
        assert!(world.store.field(field.id()).is_none());
        assert!(world.store.harvest_record(record.id()).is_none());
        assert!(world.store.property(property.id()).is_none());
        assert!(world.store.machine(machine.id()).is_none());
        assert!(world.store.field(kept.id()).is_some());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "farming.company_purged");
        assert_eq!(actions[0].after.as_ref().unwrap()["plantings"], 1);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &world.owner(),
                    PurgeCompanyDataRequest {
                        inbox: inbox("farming.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
