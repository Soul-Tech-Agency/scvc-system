mod company_purged;
mod input_purchase_opened_from_note;
mod purchase_registered;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use shared_kernel::storage::FileStorage;
use sqlx::PgPool;

use crate::application::ports::finance_directory::FinanceDirectory;
use crate::application::usecases::company_fiscal::purge::PurgeCompanyFiscalUseCase;
use crate::application::usecases::invoice::link_purchase::LinkPurchaseUseCase;
use crate::infra::database::company_fiscal_repository::PgCompanyFiscalRepository;
use crate::infra::database::invoice_repository::PgInvoiceRepository;
use company_purged::CompanyPurgedSubscriber;
use input_purchase_opened_from_note::InputPurchaseOpenedFromNoteSubscriber;
use purchase_registered::PurchaseRegisteredSubscriber;

pub fn subscribers(
    pool: PgPool,
    file_storage: Arc<dyn FileStorage>,
    finance: Arc<dyn FinanceDirectory>,
) -> Vec<Arc<dyn EventSubscriber>> {
    let invoices = Arc::new(PgInvoiceRepository::new(pool.clone()));
    vec![
        Arc::new(CompanyPurgedSubscriber::new(
            PurgeCompanyFiscalUseCase::new(
                Arc::new(PgCompanyFiscalRepository::new(pool)),
                file_storage,
            ),
        )),
        Arc::new(PurchaseRegisteredSubscriber::new(LinkPurchaseUseCase::new(
            invoices.clone(),
            finance.clone(),
        ))),
        Arc::new(InputPurchaseOpenedFromNoteSubscriber::new(
            LinkPurchaseUseCase::new(invoices, finance),
        )),
    ]
}

#[cfg(test)]
mod tests {
    use shared_kernel::events::{
        CompanyPurged, EventEnvelope, InputPurchaseOpenedFromNote, PurchaseRegistered, UserPurged,
    };
    use shared_kernel::storage::InMemoryFileStorage;
    use shared_kernel::{Actor, Caller};
    use uuid::Uuid;

    use super::*;
    use crate::application::ports::fakes::finance_directory::FakeFinanceDirectory;
    use crate::application::repositories::traits::invoice_repository::InvoiceRepository;
    use crate::application::usecases::fixtures::{purchase, received};
    use crate::enterprise::value_objects::invoice::InvoiceOperation;
    use crate::infra::database::testing::{action, migrate, outbox_types};

    fn registered() -> Vec<Arc<dyn EventSubscriber>> {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        subscribers(
            pool,
            Arc::new(InMemoryFileStorage::default()),
            Arc::new(FakeFinanceDirectory::default()),
        )
    }

    #[tokio::test]
    async fn registers_one_subscriber_per_event_fiscal_consumes() {
        let registered: Vec<(&str, &str)> = registered()
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            registered,
            [
                ("fiscal.CompanyPurged", "CompanyPurged"),
                ("fiscal.PurchaseRegistered", "PurchaseRegistered"),
                (
                    "fiscal.InputPurchaseOpenedFromNote",
                    "InputPurchaseOpenedFromNote"
                ),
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
        let finance = Arc::new(FakeFinanceDirectory::default());
        let subscriber = &subscribers(pool.clone(), storage.clone(), finance)[0];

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

    #[sqlx::test(migrations = false)]
    async fn a_purchase_of_supplies_links_its_note_once_even_when_the_event_comes_twice(
        pool: PgPool,
    ) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let repository = PgInvoiceRepository::new(pool.clone());
        repository
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();
        let input_purchase_id = Uuid::now_v7();
        let finance = FakeFinanceDirectory::default().with_input_purchase(
            company_id,
            Some(note.id()),
            purchase(input_purchase_id, "registered", true),
        );
        let storage = Arc::new(InMemoryFileStorage::default());
        let subscriber = &subscribers(pool.clone(), storage, Arc::new(finance))[2];
        let envelope = EventEnvelope::new(
            &Caller::system(None),
            &InputPurchaseOpenedFromNote {
                input_purchase_id,
                company_id,
                fiscal_invoice_id: note.id(),
            },
        );

        subscriber.handle(&envelope).await.unwrap();
        let written = outbox_types(&pool).await;
        subscriber.handle(&envelope).await.unwrap();

        let stored = repository
            .find_by_id(company_id, note.id())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            stored.operation(),
            Some(InvoiceOperation::InputPurchase(input_purchase_id))
        );
        assert_eq!(outbox_types(&pool).await, written);
    }

    #[sqlx::test(migrations = false)]
    async fn only_a_purchase_that_names_a_note_links_it(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let note = received(company_id, None);
        let repository = PgInvoiceRepository::new(pool.clone());
        repository
            .register_received(&note, &[], &action(note.id()), None)
            .await
            .unwrap();
        let purchase_id = Uuid::now_v7();
        let finance = FakeFinanceDirectory::default().with_purchase(
            company_id,
            Some(note.id()),
            purchase(purchase_id, "pending", true),
        );
        let storage = Arc::new(InMemoryFileStorage::default());
        let subscriber = &subscribers(pool, storage, Arc::new(finance))[1];

        for (named, linked) in [
            (None, None),
            (
                Some(note.id()),
                Some(InvoiceOperation::Purchase(purchase_id)),
            ),
        ] {
            let message = PurchaseRegistered {
                purchase_id,
                company_id,
                producer_id: Uuid::now_v7(),
                product_id: Uuid::now_v7(),
                harvest_id: None,
                quantity: 30_000_000,
                occurred_at: shared_kernel::now(),
                fiscal_invoice_id: named,
            };
            subscriber
                .handle(&EventEnvelope::new(&Caller::system(None), &message))
                .await
                .unwrap();

            let stored = repository
                .find_by_id(company_id, note.id())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(stored.operation(), linked, "{named:?}");
        }
    }
}
