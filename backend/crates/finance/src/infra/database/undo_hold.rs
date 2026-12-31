use std::collections::BTreeSet;

use chrono::NaiveDate;
use shared_kernel::period_lock::share_periods;
use shared_kernel::{CallerKind, RepositoryError, contention, outbox};
use sqlx::PgConnection;
use uuid::Uuid;

use super::competence::closed_among;
use super::conflict;
use crate::application::usecases::period_lock::refusal_of;
use crate::application::usecases::undo_check::{InputPurchaseHold, UndoAccounts, Versions};
use crate::enterprise::value_objects::period_touch::ClosedPeriod;

const LOCK: [&str; 2] = [
    "SELECT id, version FROM finance.sales
     WHERE company_id = $1 AND id = ANY($2)
     ORDER BY id
     FOR UPDATE NOWAIT",
    "SELECT id, version FROM finance.titles
     WHERE company_id = $1 AND id = ANY($2) AND deleted_at IS NULL
     ORDER BY id
     FOR UPDATE NOWAIT",
];

const NEW_VERSION: [&str; 2] = [
    "UPDATE finance.sales SET version = version + 1 WHERE company_id = $1 AND id = ANY($2)",
    "UPDATE finance.titles SET version = version + 1 WHERE company_id = $1 AND id = ANY($2)",
];

/// The stock's transaction, at its end: the sales and the accounts `check_undo` read are locked,
/// still as it read them, and get a new version, so a payment, or an NF-e about to be sent
/// (`claim_sale_version`), that read them before and writes later conflicts too.
/// `Conflict` when one changed since, or is being changed now: it never waits for another
/// transaction (`NOWAIT`), so it can't deadlock with a payment nor keep a load waiting for the
/// stock rows this transaction holds. Before that it takes the keys of the months the purchases'
/// Funrural is in, of an input purchase undone whole, and of the contract advances' deductions the
/// accounts have, and answers `PeriodClosed` when one was closed: the event that takes the Funrural
/// out, and gives the deductions back, can't be refused. An input purchase is held the same way, and its undo, or the one
/// of its receipt, is recorded here with its audit.
pub async fn hold_undo(
    conn: &mut PgConnection,
    company_id: Uuid,
    accounts: &UndoAccounts,
) -> Result<(), RepositoryError> {
    if accounts.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = accounts.titles.keys().copied().collect();
    let input_purchase = accounts.input_purchase.as_ref();
    let months: Vec<NaiveDate> = sqlx::query_scalar(
        "SELECT DISTINCT
                COALESCE(p.competence, date_trunc('month', p.purchased_on::timestamp)::date)
         FROM finance.titles t
         JOIN finance.purchases p ON p.id = t.origin_id AND p.company_id = t.company_id
         WHERE t.company_id = $1 AND t.id = ANY($2) AND t.origin = 'purchase'
         UNION
         SELECT date_trunc('month', purchased_on::timestamp)::date
         FROM finance.input_purchases
         WHERE company_id = $1 AND id = $3
         UNION
         SELECT date_trunc('month', s.settled_on::timestamp)::date
         FROM finance.settlements s
         JOIN finance.contract_advance_moves m
           ON m.offset_id = s.offset_id AND m.company_id = s.company_id
         JOIN finance.titles b ON b.id = s.title_id AND b.origin <> 'fixation'
         WHERE s.company_id = $1 AND s.title_id = ANY($2) AND s.deleted_at IS NULL
           AND m.reversed_at IS NULL",
    )
    .bind(company_id)
    .bind(&ids)
    .bind(input_purchase.filter(|hold| hold.whole).map(|hold| hold.id))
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
    let mut locked = Versions::new();
    for lock in LOCK {
        let rows: Vec<(Uuid, i64)> = sqlx::query_as(lock)
            .bind(company_id)
            .bind(&ids)
            .fetch_all(&mut *conn)
            .await
            .map_err(|error| contention(error.into()))?;
        locked.extend(rows);
    }
    if locked != accounts.titles {
        return Err(conflict("titles"));
    }
    for new_version in NEW_VERSION {
        sqlx::query(new_version)
            .bind(company_id)
            .bind(&ids)
            .execute(&mut *conn)
            .await?;
    }
    if let Some(hold) = input_purchase {
        record_input_undo(conn, company_id, hold).await?;
    }
    Ok(())
}

/// `Conflict` when one of them was already undone.
pub async fn undo_receipts(
    conn: &mut PgConnection,
    (company_id, input_purchase_id): (Uuid, Uuid),
    ids: &[Uuid],
    undone_by: Option<Uuid>,
    reason: Option<&str>,
) -> Result<(), RepositoryError> {
    let undone = sqlx::query(
        "UPDATE finance.input_receipts
         SET undone_at = now(), undone_by = $4, undo_reason = $5
         WHERE company_id = $1 AND input_purchase_id = $2 AND id = ANY($3) AND undone_at IS NULL",
    )
    .bind(company_id)
    .bind(input_purchase_id)
    .bind(ids)
    .bind(undone_by)
    .bind(reason)
    .execute(&mut *conn)
    .await?;
    if undone.rows_affected() != ids.len() as u64 {
        return Err(conflict("input_receipts"));
    }
    Ok(())
}

/// A receipt undone with its whole purchase keeps no reason of its own: it is the purchase's.
async fn record_input_undo(
    conn: &mut PgConnection,
    company_id: Uuid,
    hold: &InputPurchaseHold,
) -> Result<(), RepositoryError> {
    let version: Option<i64> = sqlx::query_scalar(
        "SELECT version FROM finance.input_purchases
         WHERE company_id = $1 AND id = $2
         FOR UPDATE NOWAIT",
    )
    .bind(company_id)
    .bind(hold.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(|error| contention(error.into()))?;
    if version != Some(hold.version) {
        return Err(conflict("input_purchases"));
    }
    let undone_by = match hold.action.actor {
        CallerKind::User(id) => Some(id),
        _ => None,
    };
    undo_receipts(
        conn,
        (company_id, hold.id),
        &hold.receipt_ids,
        undone_by,
        hold.reason.as_deref().filter(|_| !hold.whole),
    )
    .await?;
    sqlx::query(
        "UPDATE finance.input_purchases
         SET version = version + 1,
             undone_at = CASE WHEN $3 THEN now() END,
             undone_by = $4,
             undo_reason = $5
         WHERE company_id = $1 AND id = $2",
    )
    .bind(company_id)
    .bind(hold.id)
    .bind(hold.whole)
    .bind(undone_by.filter(|_| hold.whole))
    .bind(hold.reason.as_deref().filter(|_| hold.whole))
    .execute(&mut *conn)
    .await?;
    outbox::enqueue(conn, &hold.action, &[]).await
}

#[cfg(test)]
mod tests {
    use sqlx::PgPool;

    use super::*;
    use crate::infra::database::queries::claim_sale_version;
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
    async fn a_note_sent_at_the_same_instant_and_the_undoing_never_both_go_through(pool: PgPool) {
        migrate(&pool).await;
        let (company_id, id) = (Uuid::now_v7(), Uuid::now_v7());
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on,
                occurred_at, status, created_at)
             VALUES ($1, $2, $1, 'exit', $1, 60000, DATE '2026-11-01', now(), 'priced', now())",
        )
        .bind(id)
        .bind(company_id)
        .execute(&pool)
        .await
        .unwrap();
        let read = UndoAccounts::from([(id, 0)]);

        assert_eq!(
            claim_sale_version(&pool, company_id, id, 0).await.unwrap(),
            Some(id)
        );
        let mut undoing = pool.begin().await.unwrap();
        assert!(conflicts(hold_undo(&mut undoing, company_id, &read).await));
        undoing.rollback().await.unwrap();

        let mut undoing = pool.begin().await.unwrap();
        hold_undo(&mut undoing, company_id, &UndoAccounts::from([(id, 1)]))
            .await
            .unwrap();
        undoing.commit().await.unwrap();
        assert_eq!(
            claim_sale_version(&pool, company_id, id, 1).await.unwrap(),
            None
        );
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
        hold_undo(&mut undoing, Uuid::now_v7(), &UndoAccounts::default())
            .await
            .unwrap();
    }
}
