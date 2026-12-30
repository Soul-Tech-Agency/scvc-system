use std::collections::BTreeSet;

use chrono::NaiveDate;
use shared_kernel::period_lock::share_periods;
use shared_kernel::{RepositoryError, contention};
use sqlx::PgConnection;
use uuid::Uuid;

use super::competence::closed_among;
use super::conflict;
use crate::application::usecases::period_lock::refusal_of;
use crate::application::usecases::undo_check::UndoAccounts;
use crate::enterprise::value_objects::period_touch::ClosedPeriod;

/// The stock's transaction, at its end: the accounts `check_undo` read are locked, still as it read
/// them, and get a new version, so a payment read before them and written later conflicts too.
/// `Conflict` when one changed since, or is being changed now: it never waits for another
/// transaction (`NOWAIT`), so it can't deadlock with a payment nor keep a load waiting for the
/// stock rows this transaction holds. Before that it takes the keys of the months the purchases'
/// Funrural is in, and answers `PeriodClosed` when one was closed: the event that takes the
/// Funrural out can't be refused.
pub async fn hold_undo(
    conn: &mut PgConnection,
    company_id: Uuid,
    accounts: &UndoAccounts,
) -> Result<(), RepositoryError> {
    if accounts.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = accounts.keys().copied().collect();
    let months: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT
                COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
         FROM finance.titles t
         JOIN finance.purchases p ON p.id = t.origin_id AND p.company_id = t.company_id
         WHERE t.company_id = $1 AND t.id = ANY($2) AND t.origin = 'purchase'",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await?;
    let months: BTreeSet<NaiveDate> = months.into_iter().collect();
    let keys: Vec<(Uuid, NaiveDate)> = months.iter().map(|month| (company_id, *month)).collect();
    share_periods(conn, &keys).await?;
    if let Some(month) = closed_among(conn, company_id, &months).await?.first() {
        return Err(refusal_of(
            ClosedPeriod::Month { month: *month },
            None,
            false,
        ));
    }
    let locked: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, version FROM finance.titles
         WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL
         ORDER BY id
         FOR UPDATE NOWAIT",
    )
    .bind(company_id)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    if locked.into_iter().collect::<UndoAccounts>() != *accounts {
        return Err(conflict("titles"));
    }
    sqlx::query(
        "UPDATE finance.titles SET version = version + 1 WHERE company_id = $1 AND id = ANY($2)",
    )
    .bind(company_id)
    .bind(&ids)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::infra::database::testing::migrate;

    async fn title(pool: &PgPool, company_id: Uuid) -> Uuid {
        let (id, category_id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ($1, $2, $1::text, 'expense', now())",
        )
        .bind(category_id)
        .bind(company_id)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, created_at)
             VALUES ($1, $2, 'payable', $3, 'Conta', $4, 'manual', now())",
        )
        .bind(id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(category_id)
        .execute(pool)
        .await
        .unwrap();
        id
    }

    async fn pay(conn: &mut PgConnection, id: Uuid, read: i64) -> u64 {
        sqlx::query(
            "UPDATE finance.titles SET version = version + 1 WHERE id = $1 AND version = $2",
        )
        .bind(id)
        .bind(read)
        .execute(conn)
        .await
        .unwrap()
        .rows_affected()
    }

    fn conflicts(held: Result<(), RepositoryError>) -> bool {
        matches!(held, Err(RepositoryError::Conflict(_)))
    }

    #[sqlx::test(migrations = false)]
    async fn a_payment_at_the_same_instant_and_the_undoing_never_both_go_through(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let id = title(&pool, company_id).await;
        let read = UndoAccounts::from([(id, 0)]);

        let mut paying = pool.begin().await.unwrap();
        assert_eq!(pay(&mut paying, id, 0).await, 1);
        let mut undoing = pool.begin().await.unwrap();
        assert!(conflicts(hold_undo(&mut undoing, company_id, &read).await));
        undoing.rollback().await.unwrap();
        paying.commit().await.unwrap();

        let mut undoing = pool.begin().await.unwrap();
        assert!(conflicts(hold_undo(&mut undoing, company_id, &read).await));
        undoing.rollback().await.unwrap();

        let mut undoing = pool.begin().await.unwrap();
        hold_undo(&mut undoing, company_id, &UndoAccounts::from([(id, 1)]))
            .await
            .unwrap();
        undoing.commit().await.unwrap();
        let mut late = pool.acquire().await.unwrap();
        assert_eq!(pay(&mut late, id, 1).await, 0);
    }

    #[sqlx::test(migrations = false)]
    async fn a_close_of_the_funrural_s_month_after_the_check_refuses_the_undoing(pool: PgPool) {
        migrate(&pool).await;
        let company_id = Uuid::now_v7();
        let id = title(&pool, company_id).await;
        let purchase_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, competence,
                competence_source, status, created_at)
             VALUES ($1, $2, $3, $4, 60000, DATE '2026-11-01', DATE '2026-10-01',
                     'fiscal_invoice', 'priced', now())",
        )
        .bind(purchase_id)
        .bind(company_id)
        .bind(Uuid::now_v7())
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE finance.titles SET origin = 'purchase', origin_id = $2 WHERE id = $1")
            .bind(id)
            .bind(purchase_id)
            .execute(&pool)
            .await
            .unwrap();
        let read = UndoAccounts::from([(id, 0)]);
        let mut undoing = pool.begin().await.unwrap();
        hold_undo(&mut undoing, company_id, &read).await.unwrap();
        undoing.rollback().await.unwrap();
        sqlx::query(
            "INSERT INTO finance.month_closes
               (id, company_id, month, closed_by, closed_at, close_cause)
             VALUES (gen_random_uuid(), $1, DATE '2026-10-01', gen_random_uuid(), now(), 'manual')",
        )
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();

        let mut undoing = pool.begin().await.unwrap();
        assert!(matches!(
            hold_undo(&mut undoing, company_id, &read).await,
            Err(RepositoryError::PeriodClosed { month, .. })
                if month == "2026-10-01".parse::<NaiveDate>().unwrap()
        ));
    }

    #[sqlx::test(migrations = false)]
    async fn an_account_of_another_company_is_never_held(pool: PgPool) {
        migrate(&pool).await;
        let id = title(&pool, Uuid::now_v7()).await;
        let mut undoing = pool.begin().await.unwrap();

        assert!(conflicts(
            hold_undo(&mut undoing, Uuid::now_v7(), &UndoAccounts::from([(id, 0)])).await
        ));
        hold_undo(&mut undoing, Uuid::now_v7(), &UndoAccounts::new())
            .await
            .unwrap();
    }
}
