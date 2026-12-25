use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::testing::{migrate, reapply_after, revert_after};

const BEFORE: &str = "20261226100300";
const DOWN: &str =
    include_str!("../../../migrations/20261226100400_add_card_labels_and_reimbursements.down.sql");

async fn purpose_check(pool: &PgPool) -> (String, bool) {
    sqlx::query_as(
        "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conrelid = 'finance.offsets'::regclass AND conname = 'offsets_purpose_check'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn label(pool: &PgPool, company_id: Uuid) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO finance.card_labels (id, company_id, name, created_at)
         VALUES (gen_random_uuid(), $1, 'Cartão da Pessoa Exemplo', now()) RETURNING id",
    )
    .bind(company_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn offset(pool: &PgPool, company_id: Uuid, purpose: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO finance.offsets
           (id, company_id, purpose, amount, settled_on, created_at, reason, created_by)
         VALUES (gen_random_uuid(), $1, $2, 9000, '2026-01-10', now(),
                 'Pago com cartão de outra pessoa.', gen_random_uuid()) RETURNING id",
    )
    .bind(company_id)
    .bind(purpose)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_new_purpose_enters_and_leaves_with_what_was_there(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    let company_id = Uuid::now_v7();
    let old = offset(&pool, company_id, "encontro").await;
    let (before, _) = purpose_check(&pool).await;
    assert!(!before.contains("paid_by_other"));

    reapply_after(&pool, BEFORE).await;

    let (after, validated) = purpose_check(&pool).await;
    assert!(after.contains("'paid_by_other'"), "{after}");
    assert!(!validated);
    offset(&pool, company_id, "encontro").await;

    revert_after(&pool, BEFORE).await;
    assert_eq!(purpose_check(&pool).await, (before, true));
    let kept: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM finance.offsets WHERE id = $1)")
            .bind(old)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(kept);
}

#[sqlx::test(migrations = false)]
async fn going_back_is_refused_once_a_label_exists(pool: PgPool) {
    migrate(&pool).await;
    label(&pool, Uuid::now_v7()).await;

    let mut tx = pool.begin().await.unwrap();
    let refused = sqlx::raw_sql(DOWN).execute(&mut *tx).await.unwrap_err();

    assert!(
        refused.to_string().contains("does not go back"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn a_label_of_another_company_never_enters_an_offset(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let offset_id = offset(&pool, company_id, "paid_by_other").await;
    let foreign = label(&pool, Uuid::now_v7()).await;

    let refused = sqlx::query(
        "INSERT INTO finance.offset_card_labels (offset_id, company_id, label_id)
         VALUES ($1, $2, $3)",
    )
    .bind(offset_id)
    .bind(company_id)
    .bind(foreign)
    .execute(&pool)
    .await
    .unwrap_err();

    assert!(
        refused
            .to_string()
            .contains("offset_card_labels_label_fkey"),
        "{refused}"
    );
}

#[sqlx::test(migrations = false)]
async fn the_history_of_what_a_label_paid_is_not_rewritten(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let offset_id = offset(&pool, company_id, "paid_by_other").await;
    let label_id = label(&pool, company_id).await;
    sqlx::query(
        "INSERT INTO finance.offset_card_labels (offset_id, company_id, label_id)
         VALUES ($1, $2, $3)",
    )
    .bind(offset_id)
    .bind(company_id)
    .bind(label_id)
    .execute(&pool)
    .await
    .unwrap();

    for statement in [
        "UPDATE finance.offset_card_labels SET label_id = gen_random_uuid()",
        "DELETE FROM finance.offset_card_labels",
        "TRUNCATE finance.offset_card_labels",
    ] {
        assert!(
            sqlx::query(AssertSqlSafe(statement))
                .execute(&pool)
                .await
                .is_err(),
            "{statement}"
        );
    }
}
