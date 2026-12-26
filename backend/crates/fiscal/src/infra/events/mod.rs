mod company_purged;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::usecases::company_fiscal::purge::PurgeCompanyFiscalUseCase;
use crate::infra::database::company_fiscal_repository::PgCompanyFiscalRepository;
use company_purged::CompanyPurgedSubscriber;

pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
) -> Vec<Arc<dyn EventSubscriber>> {
    vec![Arc::new(CompanyPurgedSubscriber::new(
        PurgeCompanyFiscalUseCase::new(
            Arc::new(PgCompanyFiscalRepository::new(pool)),
            file_storage,
        ),
    ))]
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{CompanyPurged, EventEnvelope, UserPurged};
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::{Actor, Caller};
    use uuid::Uuid;

    use super::*;
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::received;
    use crate::infra::database::invoice_repository::PgInvoiceRepository;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(pool, Arc::new(InMemoryFileStorage::default()))
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_fiscal_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(registered, [("fiscal.CompanyPurged", "CompanyPurged")]);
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
    async fn a_purged_company_loses_its_notes_once_even_when_the_event_comes_twice(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let invoice = received(company_id, None);
        PgInvoiceRepository::new(pool.clone())
            .register_received(&invoice, &[], &action(invoice.id()), None)
            .await
            .unwrap();
        let envelope = EventEnvelope::new(
            &Actor::system(None, company_id),
            &CompanyPurged { company_id },
        );
        let storage = Arc::new(InMemoryFileStorage::with(
            &format!("fiscal/{company_id}/{}", Uuid::now_v7()),
            b"<NFe/>",
        ));
        let subscriber = &subscribers(pool.clone(), storage.clone())[0];

        subscriber.handle(&envelope).await.unwrap();
        subscriber.handle(&envelope).await.unwrap();

        assert!(storage.keys().is_empty());

        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM fiscal.invoices")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
        assert_eq!(
            outbox_types(&pool).await,
            ["ActionPerformed", "ActionPerformed", "FiscalNoteChanged"]
        );
    }
}
