mod company_purged;
mod stock_result;

use std::sync::Arc;

use shared_kernel::events::EventSubscriber;
use sqlx::PgPool;

use crate::application::usecases::application::apply_stock_result::ApplyApplicationStockResultUseCase;
use crate::application::usecases::company_data::purge::PurgeCompanyDataUseCase;
use crate::infra::database::application_repository::PgApplicationRepository;
use crate::infra::database::company_data_repository::PgCompanyDataRepository;
use company_purged::CompanyPurgedSubscriber;
use stock_result::StockResultSubscriber;

pub fn subscribers(pool: PgPool) -> Vec<Arc<dyn EventSubscriber>> {
    let results = ApplyApplicationStockResultUseCase::new(Arc::new(PgApplicationRepository::new(
        pool.clone(),
    )));
    let mut subscribers: Vec<Arc<dyn EventSubscriber>> =
        vec![Arc::new(CompanyPurgedSubscriber::new(
            PurgeCompanyDataUseCase::new(Arc::new(PgCompanyDataRepository::new(pool))),
        ))];
    subscribers.extend(
        StockResultSubscriber::all(results)
            .into_iter()
            .map(|subscriber| Arc::new(subscriber) as Arc<dyn EventSubscriber>),
    );
    subscribers
}

#[cfg(test)]
mod tests {
    use shared_kernel::Caller;
    use shared_kernel::events::{CompanyPurged, EventEnvelope};
    use uuid::Uuid;

    use super::*;
    use crate::infra::database::testing::{actions, migrate};

    async fn seed(pool: &PgPool, company_id: Uuid) {
        let (property, field, planting) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO farming.machines (id, company_id, name, kind, created_at)
             VALUES (gen_random_uuid(), $1, 'Trator azul', 'tractor', now())",
        )
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO farming.properties (id, company_id, name, created_at)
             VALUES ($1, $2, 'Paraúna', now());
             ",
        )
        .bind(property)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO farming.fields (id, company_id, property_id, name, area_m2, created_at)
             VALUES ($1, $2, $3, 'Talhão A', 2420000, now())",
        )
        .bind(field)
        .bind(company_id)
        .bind(property)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO farming.plantings
               (id, company_id, field_id, harvest_id, planted_area_m2, created_at)
             VALUES ($1, $2, $3, $4, 2420000, now())",
        )
        .bind(planting)
        .bind(company_id)
        .bind(field)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
        let application = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO farming.applications
               (id, company_id, planting_id, started_on, applied_area_m2, stock_status, created_at)
             VALUES ($1, $2, $3, '2025-11-10', 2420000, 'requested', now())",
        )
        .bind(application)
        .bind(company_id)
        .bind(planting)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO farming.application_items
               (application_id, product_id, position, dose_per_area, dose_area_unit, quantity)
             VALUES ($1, $2, 0, 100, 'hectare', 1000)",
        )
        .bind(application)
        .bind(Uuid::now_v7())
        .execute(pool)
        .await
        .unwrap();
    }

    async fn rows(pool: &PgPool, company_id: Uuid) -> i64 {
        sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM farming.properties WHERE company_id = $1)
                  + (SELECT count(*) FROM farming.fields WHERE company_id = $1)
                  + (SELECT count(*) FROM farming.machines WHERE company_id = $1)
                  + (SELECT count(*) FROM farming.plantings WHERE company_id = $1)
                  + (SELECT count(*) FROM farming.applications WHERE company_id = $1)
                  + (SELECT count(*) FROM farming.application_items i
                     JOIN farming.applications a ON a.id = i.application_id
                     WHERE a.company_id = $1)",
        )
        .bind(company_id)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn company_purged_erases_the_companys_rows_once_with_one_audit_record(pool: PgPool) {
        migrate(&pool).await;
        let (purged, kept) = (Uuid::now_v7(), Uuid::now_v7());
        seed(&pool, purged).await;
        seed(&pool, kept).await;
        let subscriber = &subscribers(pool.clone())[0];
        let event =
            EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id: purged });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(subscriber.name(), "farming.CompanyPurged");
        assert_eq!(rows(&pool, purged).await, 0);
        assert_eq!(rows(&pool, kept).await, 6);
        let purges: Vec<_> = actions(&pool)
            .await
            .into_iter()
            .filter(|action| action.action == "farming.company_purged")
            .collect();
        assert_eq!(purges.len(), 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["plantings"], 1);
        assert_eq!(purges[0].after.as_ref().unwrap()["applications"], 1);
    }

    #[tokio::test]
    async fn subscribes_to_the_company_purge_and_the_four_stock_answers() {
        let pool = PgPool::connect_lazy("postgres://nobody@localhost:1/none").unwrap();
        let names: Vec<(&str, &str)> = subscribers(pool)
            .iter()
            .map(|subscriber| (subscriber.name(), subscriber.event_type()))
            .collect();

        assert_eq!(
            names,
            [
                ("farming.CompanyPurged", "CompanyPurged"),
                (
                    "farming.FieldApplicationStockPosted",
                    "FieldApplicationStockPosted"
                ),
                (
                    "farming.FieldApplicationStockRejected",
                    "FieldApplicationStockRejected"
                ),
                (
                    "farming.FieldApplicationStockReversed",
                    "FieldApplicationStockReversed"
                ),
                (
                    "farming.FieldApplicationReversalRejected",
                    "FieldApplicationReversalRejected"
                ),
            ]
        );
    }
}
