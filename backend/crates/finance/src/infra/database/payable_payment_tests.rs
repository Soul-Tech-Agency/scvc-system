use std::collections::HashMap;

use sqlx::PgPool;
use uuid::Uuid;

use super::offset_purpose_migration_tests::{barter, contract, sale};
use super::queries::{PAYABLE_PAYMENTS, find_payable_payments};
use super::testing::migrate;
use crate::application::queries::payable_payment::PayableExpense::{InputPurchase, Title};
use crate::application::queries::payable_payment::{PayableExpense, PayablePayment};
use crate::application::usecases::fixtures::Kit;

struct World {
    pool: PgPool,
    kit: Kit,
    category_id: Uuid,
    account_id: Uuid,
}

async fn world(pool: PgPool) -> World {
    migrate(&pool).await;
    let kit = Kit::new();
    let (category_id, account_id) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $2, 'Obras', 'expense', now())",
    )
    .bind(category_id)
    .bind(kit.company_id)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, 'Caixa', 'cash', 0, '2026-01-01', now())",
    )
    .bind(account_id)
    .bind(kit.company_id)
    .execute(&pool)
    .await
    .unwrap();
    World {
        pool,
        kit,
        category_id,
        account_id,
    }
}

impl World {
    async fn title(&self, input_purchase_id: Option<Uuid>, installments: &[i64]) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ($1, $2, 'payable', $3, 'Cimento', $4,
                     CASE WHEN $5::uuid IS NULL THEN 'manual' ELSE 'input_purchase' END, $5,
                     now())",
        )
        .bind(id)
        .bind(self.kit.company_id)
        .bind(self.kit.supplier)
        .bind(self.category_id)
        .bind(input_purchase_id)
        .execute(&self.pool)
        .await
        .unwrap();
        for (index, amount) in installments.iter().enumerate() {
            sqlx::query(
                "INSERT INTO finance.installments
                   (title_id, company_id, number, due_on, amount, settled)
                 VALUES ($1, $2, $3, '2026-12-20', $4, 0)",
            )
            .bind(id)
            .bind(self.kit.company_id)
            .bind(index as i16 + 1)
            .bind(amount)
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }

    async fn settle(&self, title_id: Uuid, number: i16, amount: i64, offset_id: Option<Uuid>) {
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at, kind, offset_id)
             VALUES ($1, $2, $3, $4, CASE WHEN $7::uuid IS NULL THEN $5 END, $6, 0, 0,
                     '2026-12-20', now(), CASE WHEN $7::uuid IS NULL THEN 'payment'
                                               ELSE 'offset' END, $7)",
        )
        .bind(Uuid::now_v7())
        .bind(self.kit.company_id)
        .bind(title_id)
        .bind(number)
        .bind(self.account_id)
        .bind(amount)
        .bind(offset_id)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE finance.installments SET settled = settled + $3
             WHERE title_id = $1 AND number = $2",
        )
        .bind(title_id)
        .bind(number)
        .bind(amount)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn forgive(&self, title_id: Uuid, number: i16, amount: i64) -> Uuid {
        let offset_id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
             VALUES ($1, $2, $3, '2026-12-20', now(), 'creditor_forgave',
                     'Combinado com a loja.', $4)",
        )
        .bind(offset_id)
        .bind(self.kit.company_id)
        .bind(amount)
        .bind(Uuid::now_v7())
        .execute(&self.pool)
        .await
        .unwrap();
        self.settle(title_id, number, amount, Some(offset_id)).await;
        offset_id
    }

    async fn payments(
        &self,
        expenses: &[PayableExpense],
    ) -> HashMap<PayableExpense, PayablePayment> {
        find_payable_payments(&self.pool, self.kit.company_id, expenses)
            .await
            .unwrap()
    }

    async fn payment(&self, title_id: Uuid) -> Option<PayablePayment> {
        self.payments(&[Title(title_id)])
            .await
            .get(&Title(title_id))
            .copied()
    }
}

#[sqlx::test(migrations = false)]
async fn a_payable_is_open_then_partial_then_paid(pool: PgPool) {
    let world = world(pool).await;
    let title = world.title(None, &[60_000, 40_000]).await;

    let open = world.payment(title).await;
    world.settle(title, 1, 60_000, None).await;
    let partial = world.payment(title).await;
    world.settle(title, 2, 40_000, None).await;
    let paid = world.payment(title).await;

    assert_eq!(open, Some(PayablePayment::Open));
    assert_eq!(partial, Some(PayablePayment::Partial));
    assert_eq!(paid, Some(PayablePayment::Paid));
}

#[sqlx::test(migrations = false)]
async fn what_was_settled_in_a_barter_counts_as_paid(pool: PgPool) {
    let world = world(pool).await;
    let title = world.title(None, &[100_000]).await;
    let contract_id = contract(&world.pool, &world.kit).await;
    let sale_id = sale(&world.pool, &world.kit).await;
    let offset = barter(&world.pool, &world.kit, contract_id, sale_id, false).await;

    world.settle(title, 1, 100_000, Some(offset)).await;

    assert_eq!(world.payment(title).await, Some(PayablePayment::Paid));
}

#[sqlx::test(migrations = false)]
async fn what_was_forgiven_never_counts_as_paid(pool: PgPool) {
    let world = world(pool).await;
    let part = world.title(None, &[90_000, 10_000]).await;
    let whole = world.title(None, &[100_000]).await;
    let part_and_open = world.title(None, &[100_000]).await;

    world.settle(part, 1, 90_000, None).await;
    world.forgive(part, 2, 10_000).await;
    world.forgive(whole, 1, 100_000).await;
    world.forgive(part_and_open, 1, 30_000).await;

    assert_eq!(world.payment(part).await, Some(PayablePayment::Partial));
    assert_eq!(world.payment(whole).await, Some(PayablePayment::Open));
    assert_eq!(
        world.payment(part_and_open).await,
        Some(PayablePayment::Open)
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversed_forgiveness_is_not_subtracted_from_what_was_paid_after_it(pool: PgPool) {
    let world = world(pool).await;
    let title = world.title(None, &[100_000]).await;
    let offset_id = world.forgive(title, 1, 40_000).await;
    for sql in [
        "UPDATE finance.offsets SET deleted_at = now(), reversed_by = id,
           reversal_reason = 'Lançado na conta errada.' WHERE id = $1",
        "UPDATE finance.settlements SET deleted_at = now() WHERE offset_id = $1",
        "UPDATE finance.installments SET settled = 0
         WHERE title_id = (SELECT title_id FROM finance.settlements WHERE offset_id = $1)",
    ] {
        sqlx::query(sql)
            .bind(offset_id)
            .execute(&world.pool)
            .await
            .unwrap();
    }

    let reopened = world.payment(title).await;
    world.settle(title, 1, 100_000, None).await;

    assert_eq!(reopened, Some(PayablePayment::Open));
    assert_eq!(world.payment(title).await, Some(PayablePayment::Paid));
}

#[sqlx::test(migrations = false)]
async fn an_input_purchase_answers_for_its_payable_beside_the_titles(pool: PgPool) {
    let world = world(pool).await;
    let purchase_id = Uuid::now_v7();
    let payable = world.title(Some(purchase_id), &[100_000]).await;
    let manual = world.title(None, &[50_000]).await;
    world.settle(payable, 1, 25_000, None).await;

    let found = world
        .payments(&[
            InputPurchase(purchase_id),
            Title(manual),
            Title(purchase_id),
            InputPurchase(manual),
        ])
        .await;

    assert_eq!(
        found,
        HashMap::from([
            (InputPurchase(purchase_id), PayablePayment::Partial),
            (Title(manual), PayablePayment::Open),
        ])
    );
}

#[sqlx::test(migrations = false)]
async fn a_removed_title_a_receivable_and_another_companys_have_no_payment(pool: PgPool) {
    let world = world(pool).await;
    let purchase_id = Uuid::now_v7();
    let manual = world.title(None, &[50_000]).await;
    let bought = world.title(Some(purchase_id), &[50_000]).await;
    let expenses = [Title(manual), InputPurchase(purchase_id)];

    let own = world.payments(&expenses).await;
    let foreign = find_payable_payments(&world.pool, Uuid::now_v7(), &expenses)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.titles SET kind = 'receivable' WHERE id = $1")
        .bind(manual)
        .execute(&world.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
        .bind(bought)
        .execute(&world.pool)
        .await
        .unwrap();
    let after = world.payments(&expenses).await;

    assert_eq!(own.len(), 2);
    assert!(foreign.is_empty());
    assert!(after.is_empty());
    assert!(world.payments(&[]).await.is_empty());
}

fn array(ids: &[Uuid]) -> String {
    let ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    format!("{{{}}}", ids.join(","))
}

#[sqlx::test(migrations = false)]
async fn a_page_of_expenses_is_read_by_the_existing_indexes(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    for (company_id, titles) in std::iter::once((company_id, 5_000))
        .chain(std::iter::repeat_with(|| (Uuid::now_v7(), 250)).take(20))
    {
        let sql = "
            SET jit = off;
            INSERT INTO finance.categories (id, company_id, name, kind, created_at)
            VALUES ('$c', '$c', 'Despesa', 'expense', now());
            INSERT INTO finance.accounts
              (id, company_id, name, kind, opening_balance, opening_on, created_at)
            VALUES ('$c', '$c', 'Caixa', 'cash', 0, '2026-01-01', now());
            INSERT INTO finance.titles
              (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
               created_at)
            SELECT gen_random_uuid(), '$c', 'payable', gen_random_uuid(), 'Conta ' || n, '$c',
                   CASE WHEN n % 5 = 0 THEN 'input_purchase' ELSE 'manual' END,
                   CASE WHEN n % 5 = 0 THEN gen_random_uuid() END, now()
            FROM generate_series(1, $n) AS n;
            INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
            SELECT t.id, '$c', number, '2026-12-20', 10000, 10000
            FROM finance.titles t CROSS JOIN generate_series(1, 2) AS number
            WHERE t.company_id = '$c';
            INSERT INTO finance.settlements
              (id, company_id, title_id, installment_number, account_id, amount, interest,
               discount, settled_on, created_at, kind)
            SELECT gen_random_uuid(), '$c', id, 1, '$c', 10000, 0, 0, '2026-12-20', now(),
                   'payment'
            FROM finance.titles WHERE company_id = '$c';
            INSERT INTO finance.offsets
              (id, company_id, amount, settled_on, created_at, purpose, reason, created_by)
            SELECT id, '$c', 10000, '2026-12-20', now(), 'creditor_forgave',
                   'Combinado com a loja.', '$c'
            FROM finance.titles WHERE company_id = '$c';
            INSERT INTO finance.settlements
              (id, company_id, title_id, installment_number, amount, interest, discount,
               settled_on, created_at, kind, offset_id)
            SELECT gen_random_uuid(), '$c', id, 2, 10000, 0, 0, '2026-12-20', now(), 'offset', id
            FROM finance.titles WHERE company_id = '$c';"
            .replace("$c", &company_id.to_string())
            .replace("$n", &titles.to_string());
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::raw_sql("ANALYZE").execute(&pool).await.unwrap();
    let title_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM finance.titles WHERE company_id = $1 AND origin = 'manual' LIMIT 50",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let purchase_ids: Vec<Uuid> = sqlx::query_scalar(
        "SELECT origin_id FROM finance.titles
         WHERE company_id = $1 AND origin = 'input_purchase' LIMIT 50",
    )
    .bind(company_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    for mode in ["force_custom_plan", "force_generic_plan"] {
        let mut conn = pool.acquire().await.unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "SET jit = off; SET plan_cache_mode = {mode}"
        )))
        .execute(&mut *conn)
        .await
        .unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "PREPARE payments (uuid, uuid[], uuid[]) AS {PAYABLE_PAYMENTS}"
        )))
        .execute(&mut *conn)
        .await
        .unwrap();
        let lines: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (ANALYZE, TIMING OFF) EXECUTE payments ('{company_id}', '{}', '{}')",
            array(&title_ids),
            array(&purchase_ids)
        )))
        .fetch_all(&mut *conn)
        .await
        .unwrap();
        let plan = lines.join("\n");
        assert!(!plan.contains("Seq Scan"), "{mode}\n{plan}");
        for index in [
            "titles_id_company_key",
            "titles_origin_seq_key",
            "installments_pkey",
            "settlements_title_idx",
        ] {
            assert!(plan.contains(index), "{mode} {index}\n{plan}");
        }
        assert!(
            plan.contains("offsets_pkey") || plan.contains("offsets_id_company_key"),
            "{mode} offsets\n{plan}"
        );
    }
    let found = find_payable_payments(
        &pool,
        company_id,
        &title_ids
            .into_iter()
            .map(Title)
            .chain(purchase_ids.into_iter().map(InputPurchase))
            .collect::<Vec<_>>(),
    )
    .await
    .unwrap();
    assert_eq!(found.len(), 100);
    assert!(
        found
            .values()
            .all(|payment| *payment == PayablePayment::Partial)
    );
}
