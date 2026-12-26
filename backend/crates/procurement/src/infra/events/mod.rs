mod company_purged;
mod purchase_request_expense_changed;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::company::purge::PurgeCompanyProcurementUseCase;
use crate::application::usecases::purchase_request::record_expense::RecordExpenseUseCase;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use crate::infra::database::repositories;
use company_purged::CompanyPurgedSubscriber;
use purchase_request_expense_changed::PurchaseRequestExpenseChangedSubscriber;

pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    vec![
        Arc::new(PurchaseRequestExpenseChangedSubscriber::new(
            RecordExpenseUseCase::new(repositories(&pool)),
        )),
        Arc::new(CompanyPurgedSubscriber::new(
            PurgeCompanyProcurementUseCase::new(
                Arc::new(PgCompanyDataRepository::new(pool)),
                file_storage,
            ),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::{EventEnvelope, UserPurged};
    use shared_kernel::storage::InMemoryFileStorage;
    use uuid::Uuid;

    use super::*;

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        subscribers(
            PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap(),
            Arc::new(InMemoryFileStorage::default()),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_procurement_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                (
                    "procurement.PurchaseRequestExpenseChanged",
                    "PurchaseRequestExpenseChanged"
                ),
                ("procurement.CompanyPurged", "CompanyPurged"),
            ]
        );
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
}
