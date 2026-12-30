use async_trait::async_trait;
use shared_kernel::events::InboxEntry;
use shared_kernel::{RepositoryError, inbox, outbox};
use sqlx::PgPool;
use uuid::Uuid;

use super::INBOX;
use crate::application::repositories::traits::company_stock_repository::{
    CompanyStockCounts, CompanyStockRepository, RecordPurge,
};

macro_rules! own_movements {
    () => {
        "EXISTS (
           SELECT 1 FROM inventory.movement_lines l
           WHERE l.movement_id = m.id AND l.company_id = $1)
         AND NOT EXISTS (
           SELECT 1 FROM inventory.movement_lines l
           JOIN inventory.products p ON p.id = l.product_id AND p.company_id = l.company_id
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
        let (products, harvests, balances, movements, write_idempotency): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(concat!(
            "SELECT
                   (SELECT count(*) FROM inventory.products WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.harvests WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.stock_balances WHERE company_id = $1),
                   (SELECT count(*) FROM inventory.movements m WHERE ",
            own_movements!(),
            "),
                   (SELECT count(*) FROM inventory.write_idempotency WHERE company_id = $1)"
        ))
        .bind(company_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(CompanyStockCounts {
            products,
            harvests,
            balances,
            movements,
            write_idempotency,
        })
    }

    async fn purge(
        &self,
        company_id: Uuid,
        entry: &InboxEntry,
        record: RecordPurge<'_>,
    ) -> Result<Option<CompanyStockCounts>, RepositoryError> {
        let mut tx = self.pool.begin().await?;
        if !inbox::record(&mut tx, INBOX, entry).await? {
            return Ok(None);
        }
        sqlx::query(
            "SELECT m.id FROM inventory.movements m
             WHERE EXISTS (
                 SELECT 1 FROM inventory.movement_lines l
                 WHERE l.movement_id = m.id AND l.company_id = $1)
               AND EXISTS (
                 SELECT 1 FROM inventory.movement_lines l
                 WHERE l.movement_id = m.id AND l.company_id <> $1)
             ORDER BY m.id
             FOR UPDATE",
        )
        .bind(company_id)
        .execute(&mut *tx)
        .await?;
        let (products, harvests, balances, movements, write_idempotency): (
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = sqlx::query_as(concat!(
            "WITH actions AS (
                        DELETE FROM inventory.grain_debt_actions WHERE company_id = $1),
                      dismissals AS (
                        DELETE FROM inventory.negative_balance_dismissals WHERE company_id = $1),
                      movements AS (DELETE FROM inventory.movements m WHERE ",
            own_movements!(),
            " RETURNING 1),
                      balances AS (
                        DELETE FROM inventory.stock_balances WHERE company_id = $1 RETURNING 1),
                      harvests AS (
                        DELETE FROM inventory.harvests WHERE company_id = $1 RETURNING 1),
                      products AS (
                        DELETE FROM inventory.products WHERE company_id = $1 RETURNING 1),
                      keys AS (
                        DELETE FROM inventory.write_idempotency WHERE company_id = $1 RETURNING 1)
                 SELECT (SELECT count(*) FROM products), (SELECT count(*) FROM harvests),
                        (SELECT count(*) FROM balances), (SELECT count(*) FROM movements),
                        (SELECT count(*) FROM keys)"
        ))
        .bind(company_id)
        .fetch_one(&mut *tx)
        .await?;
        let counts = CompanyStockCounts {
            products,
            harvests,
            balances,
            movements,
            write_idempotency,
        };
        outbox::enqueue(&mut tx, &record(&counts), &[]).await?;
        tx.commit().await?;
        Ok(Some(counts))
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
    use shared_kernel::PageRequest;
    use shared_kernel::value_objects::MovementKind;

    use super::*;
    use crate::application::repositories::traits::harvest_repository::HarvestRepository;
    use crate::application::repositories::traits::movement_repository::{
        MovementFilter, MovementRecords, MovementRepository, NegativeBalance,
    };
    use crate::application::repositories::traits::product_repository::ProductRepository;
    use crate::application::usecases::fixtures::{inbox, soybean, soybean_harvest};
    use crate::enterprise::entities::movement::{Movement, MovementDraft, MovementLine};
    use crate::enterprise::entities::product::Product;
    use crate::enterprise::value_objects::movement::line_cost::LineCost;
    use crate::enterprise::value_objects::movement::origin::MovementOrigin;
    use crate::infra::database::harvest_repository::PgHarvestRepository;
    use crate::infra::database::movement_repository::PgMovementRepository;
    use crate::infra::database::product_repository::PgProductRepository;
    use crate::infra::database::testing::{action, migrate};

    fn records(saved: &[Movement], _: &[NegativeBalance]) -> MovementRecords {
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
        for company_id in [purged.company_id(), other.company_id()] {
            sqlx::query(
                "INSERT INTO inventory.negative_balance_dismissals
                   (id, company_id, user_id, product_id, quantity, dismissed_at)
                 VALUES ($1, $2, $2, $2, -1, now())",
            )
            .bind(Uuid::now_v7())
            .bind(company_id)
            .execute(&pool)
            .await
            .unwrap();
        }

        let record = |_: &CompanyStockCounts| action(purged.company_id());
        let counts = repository.count(purged.company_id()).await.unwrap();
        let first = repository
            .purge(purged.company_id(), &entry_inbox, &record)
            .await
            .unwrap();
        let again = repository
            .purge(purged.company_id(), &entry_inbox, &record)
            .await
            .unwrap();

        assert_eq!(
            counts,
            CompanyStockCounts {
                products: 1,
                harvests: 1,
                balances: 1,
                movements: 1,
                write_idempotency: 0,
            }
        );
        assert_eq!(first, Some(counts));
        assert_eq!(again, None);
        let dismissed: Vec<Uuid> =
            sqlx::query_scalar("SELECT company_id FROM inventory.negative_balance_dismissals")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(dismissed, [other.company_id()]);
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

    struct CrossCompany {
        origin: Uuid,
        destination: Uuid,
        origin_product: Uuid,
        destination_product: Uuid,
        transfer: Uuid,
    }

    fn soy_line(
        product: &Product,
        owner_id: Option<Uuid>,
        harvest_id: Option<Uuid>,
        quantity: i64,
    ) -> MovementLine {
        MovementLine::new(
            product.company_id(),
            product.id(),
            owner_id,
            harvest_id,
            quantity,
            LineCost::Known(0),
        )
    }

    async fn cross_company(pool: &PgPool) -> CrossCompany {
        migrate(pool).await;
        let sent = soybean(Uuid::now_v7());
        let received = soybean(Uuid::now_v7());
        let products = PgProductRepository::new(pool.clone());
        for product in [&sent, &received] {
            products
                .register(product, &action(product.id()))
                .await
                .unwrap();
        }
        let harvest = soybean_harvest(received.company_id());
        PgHarvestRepository::new(pool.clone())
            .register(&harvest, &action(harvest.id()))
            .await
            .unwrap();
        let entry = Movement::new(draft(
            MovementKind::Entry,
            vec![soy_line(&sent, None, None, 5_000)],
        ))
        .unwrap();
        let transfer = Movement::new(draft(
            MovementKind::Transfer,
            vec![
                soy_line(&sent, None, None, -1_000),
                soy_line(&received, Some(Uuid::now_v7()), Some(harvest.id()), 1_000),
            ],
        ))
        .unwrap();
        let movements = PgMovementRepository::new(pool.clone());
        for movement in [&entry, &transfer] {
            movements
                .register(std::slice::from_ref(movement), None, &records)
                .await
                .unwrap();
        }
        CrossCompany {
            origin: sent.company_id(),
            destination: received.company_id(),
            origin_product: sent.id(),
            destination_product: received.id(),
            transfer: transfer.id(),
        }
    }

    async fn snapshot(pool: &PgPool, movement_id: Uuid) -> Option<String> {
        sqlx::query_scalar(
            "SELECT row_to_json(m)::text || (
               SELECT json_agg(l ORDER BY l.line)::text
               FROM inventory.movement_lines l WHERE l.movement_id = m.id)
             FROM inventory.movements m WHERE m.id = $1",
        )
        .bind(movement_id)
        .fetch_optional(pool)
        .await
        .unwrap()
    }

    async fn lines_of(pool: &PgPool, movement_id: Uuid) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movement_lines WHERE movement_id = $1")
            .bind(movement_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    async fn purge(pool: &PgPool, company_id: Uuid) -> CompanyStockCounts {
        PgCompanyStockRepository::new(pool.clone())
            .purge(
                company_id,
                &inbox("inventory.CompanyPurged"),
                &|_: &CompanyStockCounts| action(company_id),
            )
            .await
            .unwrap()
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn deletes_a_transfer_between_companies_when_the_destination_is_purged_after_the_origin(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        let before = snapshot(&pool, s.transfer).await;

        let first = purge(&pool, s.origin).await;
        let kept = snapshot(&pool, s.transfer).await;
        let remaining = PgCompanyStockRepository::new(pool.clone())
            .count(s.destination)
            .await
            .unwrap();
        let second = purge(&pool, s.destination).await;

        assert!(before.is_some());
        assert_eq!(first.movements, 1);
        assert_eq!(kept, before);
        assert_eq!(
            (remaining.products, remaining.harvests, remaining.balances),
            (1, 1, 1)
        );
        assert_eq!(second.movements, 1);
        assert_eq!(snapshot(&pool, s.transfer).await, None);
        assert_eq!(lines_of(&pool, s.transfer).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn deletes_a_transfer_between_companies_when_the_origin_is_purged_after_the_destination(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        let before = snapshot(&pool, s.transfer).await;

        let first = purge(&pool, s.destination).await;
        let kept = snapshot(&pool, s.transfer).await;
        let remaining = PgCompanyStockRepository::new(pool.clone())
            .count(s.origin)
            .await
            .unwrap();
        let second = purge(&pool, s.origin).await;

        assert!(before.is_some());
        assert_eq!(first.movements, 0);
        assert_eq!(kept, before);
        assert_eq!(
            (remaining.products, remaining.balances, remaining.movements),
            (1, 1, 2)
        );
        assert_eq!(second.movements, 2);
        assert_eq!(snapshot(&pool, s.transfer).await, None);
        assert_eq!(lines_of(&pool, s.transfer).await, 0);
        let left: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(left, 0);
    }

    async fn waiting_on_a_lock(pool: &PgPool) -> bool {
        sqlx::query_scalar(
            "SELECT EXISTS (
               SELECT 1 FROM pg_stat_activity
               WHERE datname = current_database() AND wait_event_type = 'Lock')",
        )
        .fetch_one(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn a_purge_waits_for_the_other_end_purged_at_the_same_time_and_deletes_the_transfer(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        let mut origin = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM inventory.movements WHERE id = $1 FOR UPDATE")
            .bind(s.transfer)
            .execute(&mut *origin)
            .await
            .unwrap();
        sqlx::query("DELETE FROM inventory.products WHERE company_id = $1")
            .bind(s.origin)
            .execute(&mut *origin)
            .await
            .unwrap();
        let destination_id = s.destination;
        let destination = tokio::spawn({
            let pool = pool.clone();
            async move { purge(&pool, destination_id).await }
        });

        while !destination.is_finished() && !waiting_on_a_lock(&pool).await {
            tokio::task::yield_now().await;
        }
        origin.commit().await.unwrap();
        let purged = destination.await.unwrap();

        assert_eq!(purged.movements, 1);
        assert_eq!(snapshot(&pool, s.transfer).await, None);
        assert_eq!(lines_of(&pool, s.transfer).await, 0);
    }

    async fn product_with_stock(pool: &PgPool, quantity: i64) -> Product {
        let product = soybean(Uuid::now_v7());
        PgProductRepository::new(pool.clone())
            .register(&product, &action(product.id()))
            .await
            .unwrap();
        let entry = Movement::new(draft(
            MovementKind::Entry,
            vec![soy_line(&product, None, None, quantity)],
        ))
        .unwrap();
        PgMovementRepository::new(pool.clone())
            .register(std::slice::from_ref(&entry), None, &records)
            .await
            .unwrap();
        product
    }

    async fn transfer_between(pool: &PgPool, from: &Product, to: &Product, quantity: i64) -> Uuid {
        let transfer = Movement::new(draft(
            MovementKind::Transfer,
            vec![
                soy_line(from, None, None, -quantity),
                soy_line(to, None, None, quantity),
            ],
        ))
        .unwrap();
        PgMovementRepository::new(pool.clone())
            .register(std::slice::from_ref(&transfer), None, &records)
            .await
            .unwrap();
        transfer.id()
    }

    async fn movement_rows(pool: &PgPool) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM inventory.movements")
            .fetch_one(pool)
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn keeps_a_transfer_while_the_product_of_the_other_company_is_only_removed(pool: PgPool) {
        let s = cross_company(&pool).await;
        let before = snapshot(&pool, s.transfer).await;
        sqlx::query("UPDATE inventory.products SET deleted_at = now() WHERE company_id = $1")
            .bind(s.destination)
            .execute(&pool)
            .await
            .unwrap();

        let origin = purge(&pool, s.origin).await;

        assert_eq!(origin.movements, 1);
        assert_eq!(snapshot(&pool, s.transfer).await, before);
        assert_eq!(lines_of(&pool, s.transfer).await, 2);
        let destination = purge(&pool, s.destination).await;
        assert_eq!(destination.movements, 1);
        assert_eq!(snapshot(&pool, s.transfer).await, None);
    }

    #[sqlx::test(migrations = false)]
    async fn a_product_in_a_transfer_between_companies_cannot_be_purged_in_either_company(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        let products = PgProductRepository::new(pool.clone());

        for (company_id, product_id) in [
            (s.origin, s.origin_product),
            (s.destination, s.destination_product),
        ] {
            let product = products
                .find_by_id(company_id, product_id)
                .await
                .unwrap()
                .unwrap();

            assert!(products.in_use(company_id, product_id).await.unwrap());
            assert!(matches!(
                products.purge(&product, &action(product_id), &[]).await,
                Err(RepositoryError::Conflict(_))
            ));
            assert!(
                products
                    .find_by_id(company_id, product_id)
                    .await
                    .unwrap()
                    .is_some()
            );
        }
        assert_eq!(lines_of(&pool, s.transfer).await, 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_second_purge_of_the_same_company_changes_nothing_while_the_other_one_exists(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        purge(&pool, s.origin).await;
        let kept = snapshot(&pool, s.transfer).await;
        let rows = movement_rows(&pool).await;
        let remaining = PgCompanyStockRepository::new(pool.clone())
            .count(s.destination)
            .await
            .unwrap();

        let again = purge(&pool, s.origin).await;

        assert!(again.is_empty());
        assert_eq!(snapshot(&pool, s.transfer).await, kept);
        assert_eq!(movement_rows(&pool).await, rows);
        assert_eq!(
            PgCompanyStockRepository::new(pool.clone())
                .count(s.destination)
                .await
                .unwrap(),
            remaining
        );
    }

    #[sqlx::test(migrations = false)]
    async fn the_company_left_still_reads_the_transfer_with_both_lines(pool: PgPool) {
        let s = cross_company(&pool).await;
        purge(&pool, s.origin).await;
        let movements = PgMovementRepository::new(pool.clone());
        let page = PageRequest::new(None, None).unwrap();

        let found = movements
            .find_by_id(s.destination, s.transfer)
            .await
            .unwrap()
            .unwrap();
        let listed = movements
            .list(s.destination, &MovementFilter::default(), &page)
            .await
            .unwrap();

        assert_eq!(found.lines().len(), 2);
        assert_eq!(found.lines()[0].company_id(), s.origin);
        assert_eq!(found.lines()[1].company_id(), s.destination);
        assert_eq!(listed.total, 1);
        assert_eq!(listed.items[0].lines().len(), 2);
    }

    #[sqlx::test(migrations = false)]
    async fn a_chain_of_transfers_goes_with_the_last_company_of_each_in_any_order(pool: PgPool) {
        migrate(&pool).await;
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];

        for order in orders {
            let companies = [
                product_with_stock(&pool, 5_000).await,
                product_with_stock(&pool, 5_000).await,
                product_with_stock(&pool, 5_000).await,
            ];
            let links = [(0, 1), (1, 2)];
            let transfers = [
                transfer_between(&pool, &companies[0], &companies[1], 1_000).await,
                transfer_between(&pool, &companies[1], &companies[2], 500).await,
            ];
            let originals = [
                snapshot(&pool, transfers[0]).await,
                snapshot(&pool, transfers[1]).await,
            ];
            let mut purged = Vec::new();

            for step in order {
                let before = movement_rows(&pool).await;
                let counts = purge(&pool, companies[step].company_id()).await;
                purged.push(step);

                assert_eq!(counts.movements, before - movement_rows(&pool).await);
                for (index, (from, to)) in links.iter().enumerate() {
                    let both_purged = purged.contains(from) && purged.contains(to);
                    let expected = if both_purged {
                        (None, 0)
                    } else {
                        (originals[index].clone(), 2)
                    };
                    assert_eq!(
                        (
                            snapshot(&pool, transfers[index]).await,
                            lines_of(&pool, transfers[index]).await
                        ),
                        expected,
                        "order {order:?}, after purging company {step}, transfer {index}"
                    );
                }
            }
            assert_eq!(movement_rows(&pool).await, 0);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn purging_both_ends_of_a_transfer_at_the_same_time_deletes_it(pool: PgPool) {
        migrate(&pool).await;

        for _ in 0..10 {
            let origin = product_with_stock(&pool, 5_000).await;
            let destination = product_with_stock(&pool, 5_000).await;
            let transfer = transfer_between(&pool, &origin, &destination, 1_000).await;

            tokio::join!(
                purge(&pool, origin.company_id()),
                purge(&pool, destination.company_id())
            );

            assert_eq!(snapshot(&pool, transfer).await, None);
            assert_eq!(lines_of(&pool, transfer).await, 0);
        }
        assert_eq!(movement_rows(&pool).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn the_counts_of_both_ends_purged_at_the_same_time_add_up_to_the_movements_deleted(
        pool: PgPool,
    ) {
        migrate(&pool).await;

        for _ in 0..10 {
            let origin = product_with_stock(&pool, 5_000).await;
            let destination = product_with_stock(&pool, 5_000).await;
            transfer_between(&pool, &origin, &destination, 1_000).await;
            let before = movement_rows(&pool).await;

            let (first, second) = tokio::join!(
                purge(&pool, origin.company_id()),
                purge(&pool, destination.company_id())
            );

            assert_eq!(before, 3);
            assert_eq!(first.movements + second.movements, before);
            assert_eq!(movement_rows(&pool).await, 0);
        }
    }

    fn purge_action(
        company_id: Uuid,
        counts: &CompanyStockCounts,
    ) -> shared_kernel::events::ActionPerformed {
        shared_kernel::events::ActionPerformed::new(
            &shared_kernel::Caller::system(None),
            "inventory.company_purged",
            "company",
            company_id,
        )
        .after(serde_json::json!({ "movements": counts.movements }))
    }

    async fn purge_recording_the_counts(
        pool: &PgPool,
        company_id: Uuid,
        entry: &InboxEntry,
    ) -> Option<CompanyStockCounts> {
        PgCompanyStockRepository::new(pool.clone())
            .purge(company_id, entry, &|counts: &CompanyStockCounts| {
                purge_action(company_id, counts)
            })
            .await
            .unwrap()
    }

    async fn recorded_movements(pool: &PgPool) -> Vec<i64> {
        sqlx::query_scalar(
            "SELECT (payload->'payload'->'after'->>'movements')::bigint FROM outbox.events
             WHERE event_type = 'ActionPerformed'
               AND payload->'payload'->>'action' = 'inventory.company_purged'
             ORDER BY created_at, id",
        )
        .fetch_all(pool)
        .await
        .unwrap()
    }

    #[sqlx::test(migrations = false)]
    async fn the_audit_records_of_both_ends_purged_at_the_same_time_add_up_to_the_movements_deleted(
        pool: PgPool,
    ) {
        migrate(&pool).await;

        for round in 1..=10 {
            let origin = product_with_stock(&pool, 5_000).await;
            let destination = product_with_stock(&pool, 5_000).await;
            transfer_between(&pool, &origin, &destination, 1_000).await;
            let (origin_entry, destination_entry) = (
                inbox("inventory.CompanyPurged"),
                inbox("inventory.CompanyPurged"),
            );

            let (first, second) = tokio::join!(
                purge_recording_the_counts(&pool, origin.company_id(), &origin_entry),
                purge_recording_the_counts(&pool, destination.company_id(), &destination_entry)
            );

            let recorded = recorded_movements(&pool).await;
            assert_eq!(recorded.len(), 2 * round);
            assert_eq!(recorded.iter().sum::<i64>(), 3 * round as i64);
            assert_eq!(first.unwrap().movements + second.unwrap().movements, 3);
        }
    }

    #[sqlx::test(migrations = false)]
    async fn an_event_already_processed_records_nothing_and_does_not_call_the_callback(
        pool: PgPool,
    ) {
        let s = cross_company(&pool).await;
        let entry = inbox("inventory.CompanyPurged");
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let repository = PgCompanyStockRepository::new(pool.clone());
        let record = |counts: &CompanyStockCounts| {
            calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            purge_action(s.origin, counts)
        };

        let first = repository.purge(s.origin, &entry, &record).await.unwrap();
        let again = repository.purge(s.origin, &entry, &record).await.unwrap();

        assert_eq!(first.map(|counts| counts.movements), Some(1));
        assert_eq!(again, None);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(recorded_movements(&pool).await, [1]);
    }
}
