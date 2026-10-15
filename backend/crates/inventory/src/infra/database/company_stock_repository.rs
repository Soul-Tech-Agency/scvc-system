use async_trait::async_trait;
use shared_kernel::events::{ActionPerformed, InboxEntry};
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_stock_repository::{
    CompanyStockCounts, CompanyStockRepository,
};

macro_rules! own_movements {
    () => {
        "m.company_id = $1 AND NOT EXISTS (
           SELECT 1 FROM inventory.movement_lines l
           WHERE l.movement_id = m.id AND l.company_id <> $1)"
    };
}

pub struct PgCompanyStockRepository {
    pool: PgPool,
}

impl PgCompanyStockRepository {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl CompanyStockRepository for PgCompanyStockRepository {
    async fn count(&self, company_id: Uuid) -> Result<CompanyStockCounts, RepositoryError> {
        let (products, harvests, balances, movements): (i64, i64, i64, i64) =
            sqlx::query_as(concat!(
                "SELECT
                   (SELECT count(*) FROM inventory.products WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.harvests WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.stock_balances WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.movements m WHERE ",
                own_movements!(),
                ")"
            ))
            .bind(company_id)
            .fetch_one(&self.pool)
            .await?;
        Ok(CompanyStockCounts {
            products,
            harvests,
            balances,
            movements,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        action: &ActionPerformed,
        entry: &InboxEntry,
    ) -> Result<bool, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(false);
        }
        sqlx::query(concat!(
            "DELETE FROM inventory.movements m WHERE ",
            own_movements!()
        ))
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "WITH balances AS (DELETE FROM inventory.stock_balances WHERE company_id = $1),
                  harvests AS (DELETE FROM inventory.harvests WHERE company_id = $1)
             DELETE FROM inventory.products WHERE company_id = $1",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        outbox::enqueue(&mut tx, action, &[]).await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn record_inbox(&self, entry: &InboxEntry) -> Result<(), RepositoryError> {
        let mut conn = self.pool.acquire().await?;
        inbox::record(&mut conn, INBOX, entry).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::{
        MovementRecords, MovementRepository,
    };
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{inbox, soybean, soybean_harvest};
    use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate};

    fn records(saved: &[Movement]) -> MovementRecords {
        MovementRecords {
            actions: saved.iter().map(|movement| action(movement.id())).collect(),
            events: Vec::new(),
        }
    }

    fn draft(kind: MovementKind, lines: Vec<MovementLine>) -> MovementDraft {
        MovementDraft {
            company_id: lines[0].company_id(),
            kind,
            origin: MovementOrigin::Manual,
            transfer_purpose: None,
            reason: None,
            counterparty_id: None,
            used_in_harvest_id: None,
            occurred_at: Utc::now(),
            lines,
        }
    }

    #[sqlx::test(migrations = false)]
    async fn purges_the_company_stock_but_keeps_transfers_to_other_companies(pool: PgPool) {
        migrate(&pool).await;
        let purged = soybean(Uuid::now_v7());
        let other = soybean(Uuid::now_v7());
        let products = PgProductRepository::new(pool.clone());
        for product in [&purged, &other] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(purged.company_id());
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let line = |product: &crate::enterprise::entities::product::Product, quantity| {
            MovementLine::new(
                product.company_id(),
                product.id(),
                None,
                None,
                quantity,
                LineCost::Known(0),
            )
        };
        let movements = PgMovementRepository::new(pool.clone());
        let entry = Movement::new(draft(MovementKind::Entry, vec![line(&purged, 5_000)])).unwrap();
        let outgoing = Movement::new(draft(
            MovementKind::Transfer,
            vec![line(&purged, -1_000), line(&other, 1_000)],
        ))
        .unwrap();
        let incoming = Movement::new(draft(MovementKind::Entry, vec![line(&other, 700)])).unwrap();
        for movement in [&entry, &outgoing, &incoming] {
            movements
                .register(std::slice::from_ref(movement), None, &records)
                .await
                .unwrap();
        }
        let repository = PgCompanyStockRepository::new(pool.clone());
        let entry_inbox = inbox("inventory.CompanyPurged");

        let counts = repository.count(purged.company_id()).await.unwrap();
        let first = repository
            .purge(
                purged.company_id(),
                &action(purged.company_id()),
                &entry_inbox,
            )
            .await
            .unwrap();
        let again = repository
            .purge(
                purged.company_id(),
                &action(purged.company_id()),
                &entry_inbox,
            )
            .await
            .unwrap();

        assert_eq!(
            counts,
            CompanyStockCounts {
                products: 1,
                harvests: 1,
                balances: 1,
                movements: 1,
            }
        );
        assert!(first);
        assert!(!again);
        assert!(
            repository
                .count(purged.company_id())
                .await
                .unwrap()
                .is_empty()
        );
        let kept: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM inventory.movements ORDER BY id")
            .fetch_all(&pool)
            .await
            .unwrap();
        let mut expected = vec![outgoing.id(), incoming.id()];
        expected.sort();
        assert_eq!(kept, expected);
        assert_eq!(
            repository.count(other.company_id()).await.unwrap().balances,
            1
        );
    }
}
