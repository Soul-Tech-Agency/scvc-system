mod company_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use company_purged::CompanyPurgedSubscriber;

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    vec![Arc::new(CompanyPurgedSubscriber::new(
        PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(pool))),
    ))]
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::{CompanyPurged, EventEnvelope, UserPurged};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::DryingCostItemRepository;
    use crate::enterprise::entities::drying_cost_items::DryingCostItems;
    use crate::infra::database::cost_item_repository::PgDryingCostItemRepository;
    use crate::infra::database::testing::{actions, migrate};

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        subscribers(PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap())
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_drying_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(registered, [("drying.CompanyPurged", "CompanyPurged")]);
    }

    #[tokio::test]
    async fn a_payload_that_does_not_decode_fails_with_a_fixed_text() {
        for subscriber in registered() {
            let envelope = EventEnvelope {
                event_type: subscriber.event_type().to_string(),
                ..EventEnvelope::new(
                    &Caller::system(None),
                    &UserPurged {
                        user_id: Uuid::now_v7(),
                    },
                )
            };

            let error = subscriber.handle(&envelope).await.unwrap_err().to_string();

            assert_eq!(
                error,
                format!("could not decode the {} payload", subscriber.event_type())
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn a_company_purge_delivered_twice_erases_the_company_once(pool: PgPool) {
        migrate(&pool).await;
        let (company, other) = (Uuid::now_v7(), Uuid::now_v7());
        let repository = PgDryingCostItemRepository::new(pool.clone());
        for id in [company, other] {
            repository
                .replace(
                    &DryingCostItems::new(id, &[(Uuid::now_v7(), 100), (Uuid::now_v7(), 50)])
                        .unwrap(),
                    &shared_kernel::events::ActionPerformed::new(
                        &Caller::system(None),
                        "drying.test",
                        "test",
                        id,
                    ),
                )
                .await
                .unwrap();
        }
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &CompanyPurged {
                company_id: company,
            },
        );

        let subscribers = subscribers(pool.clone());
        for _ in 0..2 {
            subscribers[0].handle(&envelope).await.unwrap();
        }

        assert!(repository.find(company).await.unwrap().items().is_empty());
        assert_eq!(repository.find(other).await.unwrap().items().len(), 2);
        let records = actions(&pool, "drying.company_purged").await;
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["after"]["cost_items"], 2);
    }
}
