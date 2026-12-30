use shared_kernel::{RepositoryError, contention};
use sqlx::PgConnection;
use uuid::Uuid;

use super::conflict;
use crate::application::usecases::undo_check::UndoAccounts;

/// The stock's transaction, at its end: the accounts `check_undo` read are locked, still as it read
/// them, and get a new version, so a payment read before them and written later conflicts too.
/// `Conflict` when one changed since, or is being changed now: it never waits for another
/// transaction (`NOWAIT`), so it can't deadlock with a payment nor keep a load waiting for the
/// stock rows this transaction holds.
pub async fn hold_undo(
    conn: &mut PgConnection,
    company_id: Uuid,
    accounts: &UndoAccounts,
) -> Result<(), RepositoryError> {
    if accounts.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = accounts.keys().copied().collect();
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
