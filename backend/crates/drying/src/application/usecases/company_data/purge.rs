use std::sync::Arc;

use serde_json::json;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{Actor, UseCaseError};

use crate::application::repositories::traits::{CompanyDataCounts, CompanyDataRepository};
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
            "drying.company_purged",
            "company",
            actor.company_id(),
        )
        .after(json!({
            "cost_items": counts.cost_items,
            "dryers": counts.dryers,
            "silos": counts.silos,
            "shifts": counts.shifts,
            "readings": counts.readings,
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
    use crate::application::usecases::fixtures::{World, inbox, owner, system};

    #[tokio::test]
    async fn deletes_the_company_data_once_with_counts_and_keeps_other_companies() {
        let world = World::new();
        let other = Uuid::now_v7();
        world
            .store
            .replace_for_test(world.company_id, &[(world.lenha, 100), (world.agua, 50)]);
        world.store.replace_for_test(other, &[(world.lenha, 100)]);
        let dryer = world.dryer("Secador 1");
        world.silo("Silo 1");
        world.silo("Silo 2");
        let mut shift = crate::enterprise::entities::shift::Shift::open(
            world.company_id,
            crate::enterprise::entities::shift::OpenShift {
                dryer_id: dryer,
                date: crate::application::usecases::fixtures::date("2026-03-15"),
                period: crate::enterprise::value_objects::shift_period::ShiftPeriod::Day,
                operator_user_id: Uuid::now_v7(),
                helper_name: None,
                product_id: None,
                notes: None,
            },
            crate::application::usecases::fixtures::date("2026-03-15"),
        )
        .unwrap();
        let reading = shift
            .reading(
                Uuid::now_v7(),
                crate::application::usecases::fixtures::at("2026-03-15T07:00:00-03:00"),
                &crate::enterprise::entities::shift::ReadingValues {
                    moisture_in: Some(18.into()),
                    ..Default::default()
                },
                crate::application::usecases::fixtures::at("2026-04-01T00:00:00Z"),
            )
            .unwrap();
        shift.put_reading(reading);
        world.store.add_shift(shift);
        let usecase = PurgeCompanyDataUseCase::new(world.store.clone());
        let entry = inbox("drying.CompanyPurged");

        let first = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();
        let again = usecase
            .handle(
                &system(world.company_id),
                PurgeCompanyDataRequest { inbox: entry },
            )
            .await
            .unwrap();

        assert_eq!(
            first.data,
            Some(CompanyDataCounts {
                cost_items: 2,
                dryers: 1,
                silos: 2,
                shifts: 1,
                readings: 1,
            })
        );
        assert!(world.store.dryer(dryer).is_none());
        assert_eq!(
            world.store.actions()[0].after.as_ref().unwrap()["readings"],
            1
        );
        assert_eq!(again.data, None);
        assert!(world.store.cost_items(world.company_id).is_none());
        assert!(world.store.cost_items(other).is_some());
        assert_eq!(world.store.actions().len(), 1);
        assert_eq!(world.store.actions()[0].action, "drying.company_purged");
    }

    #[tokio::test]
    async fn only_the_system_purges() {
        let world = World::new();

        assert!(matches!(
            PurgeCompanyDataUseCase::new(world.store.clone())
                .handle(
                    &owner(world.company_id),
                    PurgeCompanyDataRequest {
                        inbox: inbox("drying.CompanyPurged")
                    }
                )
                .await,
            Err(UseCaseError::Forbidden("system"))
        ));
    }
}
