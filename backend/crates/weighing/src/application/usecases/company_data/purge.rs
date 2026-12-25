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
            "weighing.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({
            "scales": counts.scales,
            "tickets": counts.tickets,
            "participant_aliases": counts.participant_aliases,
            "product_aliases": counts.product_aliases,
            "discount_aliases": counts.discount_aliases,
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
    use uuid::Uuid;

    use super::*;
    use crate::application::usecases::fixtures::{World, inbox, owner, scale, system};

    fn usecase(world: &World) -> PurgeCompanyDataUseCase {
        PurgeCompanyDataUseCase::new(world.store.clone())
    }

    #[tokio::test]
    async fn purges_every_scale_ticket_and_alias_of_the_company_once() {
        let world = World::new();
        world.import(&owner(world.company_id)).await;
        let other = scale(Uuid::now_v7(), "Outra");
        world.store.add_scale(other.clone());
        world.store.forget_writes();
        let entry = inbox("weighing.CompanyPurged");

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
                scales: 1,
                tickets: 1,
                participant_aliases: 2,
                product_aliases: 1,
                discount_aliases: 1,
                write_idempotency: 0,
            })
        );
        assert_eq!(again.data, None);
        assert!(world.store.tickets().is_empty());
        assert!(world.store.scale(world.scale.id()).is_none());
        assert!(world.store.scale(other.id()).is_some());
        let actions = world.store.actions();
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].action, "weighing.company_purged");
        assert_eq!(actions[0].after.as_ref().unwrap()["tickets"], 1);
    }

    #[tokio::test]
    async fn only_the_system_runs_it() {
        let world = World::new();

        assert!(matches!(
            usecase(&world)
                .handle(
                    &owner(world.company_id),
                    PurgeCompanyDataRequest {
                        inbox: inbox("weighing.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
