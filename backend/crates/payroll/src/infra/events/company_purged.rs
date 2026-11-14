use async_trait::async_trait;
use shared_kernel::Actor;
use shared_kernel::events::{CompanyPurged, Event, EventEnvelope, EventSubscriber, InboxEntry};

use crate::application::usecases::company::purge::{
    PurgeCompanyPayrollRequest, PurgeCompanyPayrollUseCase,
};

pub struct CompanyPurgedSubscriber {
    usecase: PurgeCompanyPayrollUseCase,
}

impl CompanyPurgedSubscriber {
    pub fn new(usecase: PurgeCompanyPayrollUseCase) -> Self {
        Self { usecase }
    }
}

#[async_trait]
impl EventSubscriber for CompanyPurgedSubscriber {
    fn name(&self) -> &'static str {
        "payroll.CompanyPurged"
    }

    fn event_type(&self) -> &'static str {
        CompanyPurged::TYPE
    }

    async fn handle(
        &self,
        event: &EventEnvelope,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let payload: CompanyPurged = event
            .decode()
            .map_err(|_| "could not decode the CompanyPurged payload")?;

        let response = self
            .usecase
            .handle(
                &Actor::system(event.request_id, payload.company_id),
                PurgeCompanyPayrollRequest {
                    inbox: Some(InboxEntry {
                        event_id: event.id,
                        subscriber: self.name(),
                    }),
                },
            )
            .await?;

        tracing::debug!(
            event_id = %event.id,
            purged = response.data.is_some(),
            files = response.files,
            "CompanyPurged handled"
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use shared_kernel::Caller;
    use shared_kernel::storage::{FileStorage, InMemoryFileStorage};
    use sqlx::PgPool;
    use uuid::Uuid;

    use super::*;
    use crate::infra::database::testing::{actions, migrate};

    async fn cost_centers(pool: &PgPool, company_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM payroll.cost_centers WHERE company_id = $1")
            .bind(company_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn cost_center(pool: &PgPool, company_id: Uuid) {
        sqlx::query(
            "INSERT INTO payroll.cost_centers (id, company_id, kind, name, name_key, version, created_at)
             VALUES ($1, $2, 'silo', 'Silo 1', 'silo 1', 1, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
    }

    #[sqlx::test(migrations = false)]
    async fn purges_only_that_company_once_per_event(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let other = Uuid::now_v7();
        cost_center(&pool, company_id).await;
        cost_center(&pool, other).await;
        let storage = Arc::new(InMemoryFileStorage::default());
        storage.insert(&format!("payroll/{company_id}/{}", Uuid::now_v7()), b"pdf");
        let subscriber = &super::super::subscribers(pool.clone(), storage.clone())[0];
        let event = EventEnvelope::new(&Caller::system(None), &CompanyPurged { company_id });

        subscriber.handle(&event).await.unwrap();
        subscriber.handle(&event).await.unwrap();

        assert_eq!(subscriber.name(), "payroll.CompanyPurged");
        assert_eq!(subscriber.event_type(), CompanyPurged::TYPE);
        assert_eq!(cost_centers(&pool, company_id).await, 0);
        assert_eq!(cost_centers(&pool, other).await, 1);
        assert!(
            storage
                .delete_prefix(&format!("payroll/{company_id}/"))
                .await
                .unwrap()
                == 0
        );
        assert_eq!(actions(&pool, "payroll.company_purged").await.len(), 1);
    }
}
