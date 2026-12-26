use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use uuid::Uuid;

use super::testing::{migrate, reapply_after, revert_after};

const BEFORE: &str = "20261226100500";
const M4: &str =
    include_str!("../../../migrations/20261226100400_add_card_labels_and_reimbursements.up.sql");
const UP: &str = include_str!("../../../migrations/20261226100600_add_intercompany_refunds.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261226100600_add_intercompany_refunds.down.sql");
const CHECKS: [(&str, &[&str]); 3] = [
    (
        "titles_origin_check",
        &[
            "'intercompany_refund_receivable'",
            "'intercompany_refund_payable'",
        ],
    ),
    (
        "titles_partner_check",
        &[
            "'intercompany_refund_receivable'",
            "'intercompany_refund_payable'",
        ],
    ),
    ("offsets_purpose_check", &["'intercompany_refund'"]),
];

async fn run(conn: &mut PgConnection, sql: &str) -> Result<(), String> {
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Runs what must fail, and takes the transaction back to where it was.
async fn refusal(conn: &mut PgConnection, sql: &str) -> String {
    run(conn, "SAVEPOINT tried").await.unwrap();
    let refused = run(conn, sql).await.expect_err(sql);
    run(conn, "ROLLBACK TO SAVEPOINT tried").await.unwrap();
    refused
}

async fn check(conn: &mut PgConnection, name: &str) -> (String, bool) {
    sqlx::query_as(
        "SELECT pg_get_constraintdef(oid), convalidated FROM pg_constraint
         WHERE conname = $1 AND connamespace = 'finance'::regnamespace",
    )
    .bind(name)
    .fetch_one(conn)
    .await
    .unwrap()
}

async fn checks(pool: &PgPool) -> Vec<(String, bool)> {
    let mut conn = pool.acquire().await.unwrap();
    let mut found = Vec::new();
    for (name, _) in CHECKS {
        found.push(check(&mut conn, name).await);
    }
    let guard = sqlx::query_scalar(
        "SELECT pg_get_functiondef('finance.assert_offsets_checks_known()'::regprocedure)",
    )
    .fetch_one(&mut *conn)
    .await
    .unwrap();
    found.push((guard, true));
    found
}

/// The two companies of one payment: `farm` had the expense, `card` lent the account.
struct Pair {
    farm: Uuid,
    card: Uuid,
}

impl Pair {
    fn new() -> Self {
        Self {
            farm: Uuid::now_v7(),
            card: Uuid::now_v7(),
        }
    }

    async fn category(&self, pool: &PgPool, is_payroll: bool) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO finance.categories (id, company_id, name, kind, is_payroll, created_at)
             VALUES (gen_random_uuid(), $1, gen_random_uuid()::text, 'expense', $2, now())
             RETURNING id",
        )
        .bind(self.farm)
        .bind(is_payroll)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    async fn payment(&self, pool: &PgPool, settlement: Uuid) -> Uuid {
        sqlx::query_scalar(
            "INSERT INTO finance.intercompany_payments
               (id, expense_company_id, settlement_id, payable_title_id, account_company_id,
                account_id, transaction_id, receivable_title_id, expense_company_name,
                account_company_name, account_name, description, net_amount, settled_on,
                created_by, created_at)
             VALUES (gen_random_uuid(), $1, $2, gen_random_uuid(), $3, gen_random_uuid(),
                     gen_random_uuid(), gen_random_uuid(), 'Fazenda Exemplo', 'Comércio Exemplo',
                     'Conta Exemplo', 'Despesa Exemplo', 100, '2026-01-10', gen_random_uuid(),
                     now()) RETURNING id",
        )
        .bind(self.farm)
        .bind(settlement)
        .bind(self.card)
        .fetch_one(pool)
        .await
        .unwrap()
    }

    /// A payment of a title of the category, whose settlement may have been reversed.
    async fn paid(&self, pool: &PgPool, category_id: Uuid, reversed: bool) -> Uuid {
        let settlement = Uuid::now_v7();
        let payment = self.payment(pool, settlement).await;
        let title: Uuid = sqlx::query_scalar(
            "INSERT INTO finance.titles
               (id, company_id, kind, description, category_id, origin, created_at)
             VALUES (gen_random_uuid(), $1, 'payable', 'Despesa Exemplo', $2, 'manual', now())
             RETURNING id",
        )
        .bind(self.farm)
        .bind(category_id)
        .fetch_one(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, intercompany_payment_id, deleted_at)
             VALUES ($1, $2, $3, 1, 100, 0, 0, '2026-01-10', now(), 'intercompany', $4,
                     CASE WHEN $5 THEN now() END)",
        )
        .bind(settlement)
        .bind(self.farm)
        .bind(title)
        .bind(payment)
        .bind(reversed)
        .execute(pool)
        .await
        .unwrap();
        payment
    }

    fn refund(&self, payment: Uuid) -> String {
        refund_of(payment, self.farm, self.card)
    }
}

/// A refund of 100 with 40 of it still owed back, so both sides have a pair of titles too.
fn refund_of(payment: Uuid, farm: Uuid, card: Uuid) -> String {
    format!(
        "INSERT INTO finance.intercompany_refunds
           (id, payment_id, amount, reduced_amount, payroll, refunded_on, expense_company_id,
            expense_refund_id, expense_reduction_id, expense_receivable_id, account_company_id,
            account_transaction_id, account_reduction_id, account_payable_id, created_by,
            created_at)
         VALUES (gen_random_uuid(), '{payment}', 100, 60, false, '2026-01-20', '{farm}',
                 gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), '{card}',
                 gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), '{farm}', now())"
    )
}

fn purging(company: Uuid) -> String {
    format!("SELECT set_config('finance.purging_company', '{company}:' || txid_current(), true);")
}

const FARM_SIDE_GONE: &str = "UPDATE finance.intercompany_refunds
   SET expense_company_id = NULL, expense_refund_id = NULL, expense_reduction_id = NULL,
       expense_receivable_id = NULL;";
const CARD_SIDE_GONE: &str = "UPDATE finance.intercompany_refunds
   SET account_company_id = NULL, account_transaction_id = NULL, account_reduction_id = NULL,
       account_payable_id = NULL;";

#[sqlx::test(migrations = false)]
async fn every_check_gains_the_refunds_is_validated_next_and_goes_back_to_its_text(pool: PgPool) {
    migrate(&pool).await;
    for (name, values) in CHECKS {
        let (definition, validated) = check(&mut pool.acquire().await.unwrap(), name).await;
        assert!(validated, "{name}");
        for value in values {
            assert!(definition.contains(value), "{name}: {definition}");
        }
    }
    let after = checks(&pool).await;

    revert_after(&pool, BEFORE).await;
    let before = checks(&pool).await;
    for (definition, validated) in &before {
        assert!(*validated && !definition.contains("refund"), "{definition}");
    }
    let guard = &M4[M4.find("CREATE OR REPLACE FUNCTION").unwrap()
        ..M4.find("REVOKE EXECUTE ON FUNCTION").unwrap()];
    run(&mut pool.acquire().await.unwrap(), guard)
        .await
        .unwrap();
    assert_eq!(checks(&pool).await, before);
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, UP).await.unwrap();
    for (name, _) in CHECKS {
        assert!(!check(&mut tx, name).await.1, "{name}");
    }
    tx.rollback().await.unwrap();

    reapply_after(&pool, BEFORE).await;
    assert_eq!(checks(&pool).await, after);
    revert_after(&pool, BEFORE).await;
    assert_eq!(checks(&pool).await, before);
}

#[sqlx::test(migrations = false)]
async fn a_check_in_an_unknown_shape_stops_the_migration(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;

    for (table, name, body, shape) in [
        (
            "titles",
            "titles_origin_check",
            "origin IN ('manual', 'gift')",
            "titles_origin_check is not in a known shape",
        ),
        (
            "titles",
            "titles_partner_check",
            "partner_id IS NOT NULL",
            "titles_partner_check is not in a known shape",
        ),
        (
            "offsets",
            "offsets_purpose_check",
            "purpose IN ('barter', 'encontro')",
            "offsets_purpose_check is not in a known shape",
        ),
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(
            &mut tx,
            &format!(
                "ALTER TABLE finance.{table} DROP CONSTRAINT {name};
                 ALTER TABLE finance.{table} ADD CONSTRAINT {name} CHECK ({body})"
            ),
        )
        .await
        .unwrap();
        let refused = run(&mut tx, UP).await.unwrap_err();
        assert!(refused.contains(shape), "{refused}");
    }
}

#[sqlx::test(migrations = false)]
async fn what_was_already_paid_says_whether_it_was_payroll(pool: PgPool) {
    migrate(&pool).await;
    revert_after(&pool, BEFORE).await;
    let pair = Pair::new();
    let common = pair.category(&pool, false).await;
    let payroll = pair.category(&pool, true).await;
    let expected = [
        (pair.paid(&pool, common, false).await, Some(false)),
        (pair.paid(&pool, payroll, false).await, Some(true)),
        (pair.paid(&pool, payroll, true).await, Some(true)),
        (pair.payment(&pool, Uuid::now_v7()).await, None),
    ];
    let rows = "SELECT count(*), sum(net_amount)::bigint FROM finance.intercompany_payments";
    let before: (i64, i64) = sqlx::query_as(rows).fetch_one(&pool).await.unwrap();

    reapply_after(&pool, BEFORE).await;

    for (payment, payroll) in expected {
        let mark: Option<bool> =
            sqlx::query_scalar("SELECT payroll FROM finance.intercompany_payments WHERE id = $1")
                .bind(payment)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(mark, payroll);
    }
    let after: (i64, i64) = sqlx::query_as(rows).fetch_one(&pool).await.unwrap();
    assert_eq!(after, before);
}

#[sqlx::test(migrations = false)]
async fn going_back_is_refused_while_anything_of_a_refund_exists(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let category = pair.category(&pool, false).await;
    let company = pair.farm;

    for sql in [
        pair.refund(payment),
        format!(
            "INSERT INTO finance.offsets
               (id, company_id, purpose, amount, settled_on, created_at, reason, created_by)
             VALUES (gen_random_uuid(), '{company}', 'intercompany_refund', 60, '2026-01-20',
                     now(), 'Reembolso entre companhias.', gen_random_uuid())"
        ),
        format!(
            "INSERT INTO finance.titles
               (id, company_id, kind, description, category_id, origin, origin_id, created_at)
             VALUES (gen_random_uuid(), '{company}', 'receivable', 'Reembolso Exemplo',
                     '{category}', 'intercompany_refund_receivable', '{payment}', now())"
        ),
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &sql).await.unwrap();
        let refused = run(&mut tx, DOWN).await.unwrap_err();
        assert!(refused.contains("does not go back"), "{refused}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_refund_names_the_two_companies_of_a_payment_that_stands(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let mut tx = pool.begin().await.unwrap();

    for (farm, card) in [
        (Uuid::now_v7(), pair.card),
        (pair.farm, Uuid::now_v7()),
        (pair.card, pair.farm),
    ] {
        let refused = refusal(&mut tx, &refund_of(payment, farm, card)).await;
        assert!(refused.contains("card_mismatch"), "{refused}");
    }
    run(&mut tx, &pair.refund(payment)).await.unwrap();
    run(
        &mut tx,
        "UPDATE finance.intercompany_payments SET deleted_at = now(), deleted_by = id",
    )
    .await
    .unwrap();
    let refused = refusal(&mut tx, &pair.refund(payment)).await;
    assert!(refused.contains("card_mismatch"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn a_refund_waits_for_the_reversal_of_its_payment_and_is_refused(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let mut reversal = pool.begin().await.unwrap();
    run(
        &mut reversal,
        "UPDATE finance.intercompany_payments SET deleted_at = now(), deleted_by = id",
    )
    .await
    .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let sql = pair.refund(payment);
    let refund = tokio::spawn(async move { run(&mut conn, &sql).await });
    let waits = async {
        while sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM pg_stat_activity
             WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
            == 0
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(10), waits)
        .await
        .unwrap();

    reversal.commit().await.unwrap();

    let refused = refund.await.unwrap().unwrap_err();
    assert!(refused.contains("card_mismatch"), "{refused}");
}

#[sqlx::test(migrations = false)]
async fn each_side_of_a_refund_matches_what_was_reduced(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let whole = pair.refund(payment);
    let three = "gen_random_uuid(), gen_random_uuid(), gen_random_uuid(), ";
    let two = "gen_random_uuid(), gen_random_uuid(), NULL, ";
    let nothing_owed = whole.replace(three, two);
    assert_eq!(nothing_owed.matches("NULL").count(), 2);
    let mut tx = pool.begin().await.unwrap();

    for (sql, name) in [
        (
            nothing_owed.replace("100, 60,", "100, 101,"),
            "intercompany_refunds_amount_check",
        ),
        (
            whole.replace("100, 60,", "100, 100,"),
            "intercompany_refunds_account_side",
        ),
        (
            whole.replace("100, 60,", "100, 0,"),
            "intercompany_refunds_account_side",
        ),
    ] {
        let refused = refusal(&mut tx, &sql).await;
        assert!(refused.contains(name), "{refused}");
    }
    run(&mut tx, &nothing_owed.replace("100, 60,", "100, 100,"))
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_refund_changes_only_by_its_reversal_once(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &pair.refund(payment)).await.unwrap();

    let refused = refusal(
        &mut tx,
        "UPDATE finance.intercompany_refunds SET reversed_at = now()",
    )
    .await;
    assert!(
        refused.contains("intercompany_refunds_reversed"),
        "{refused}"
    );
    let reverse = "UPDATE finance.intercompany_refunds SET reversed_at = now(), reversed_by = id";
    for sql in [
        "UPDATE finance.intercompany_refunds SET amount = 90",
        "UPDATE finance.intercompany_refunds
         SET reversed_at = now(), reversed_by = id, payroll = true",
        FARM_SIDE_GONE,
        "DELETE FROM finance.intercompany_refunds",
        "TRUNCATE finance.intercompany_refunds",
    ] {
        let refused = refusal(&mut tx, sql).await;
        assert!(refused.contains("append_only"), "{refused}");
    }
    run(&mut tx, reverse).await.unwrap();
    for sql in [
        reverse,
        "UPDATE finance.intercompany_refunds SET reversed_at = NULL, reversed_by = NULL",
    ] {
        let refused = refusal(&mut tx, sql).await;
        assert!(refused.contains("append_only"), "{refused}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_transaction_is_of_one_standing_refund(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    let transaction = Uuid::now_v7();
    let refund = pair.refund(payment).replace(
        &format!("'{}',\n                 gen_random_uuid()", pair.card),
        &format!("'{}', '{transaction}'", pair.card),
    );
    assert!(refund.contains(&transaction.to_string()), "{refund}");
    let mut tx = pool.begin().await.unwrap();
    run(&mut tx, &refund).await.unwrap();

    let refused = refusal(&mut tx, &refund).await;
    assert!(
        refused.contains("intercompany_refunds_transaction_live_key"),
        "{refused}"
    );
    run(
        &mut tx,
        "UPDATE finance.intercompany_refunds SET reversed_at = now(), reversed_by = id",
    )
    .await
    .unwrap();
    run(&mut tx, &refund).await.unwrap();

    run(&mut tx, &purging(pair.card)).await.unwrap();
    run(&mut tx, CARD_SIDE_GONE).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_purge_clears_only_its_side_and_the_last_side_takes_the_row(pool: PgPool) {
    migrate(&pool).await;
    let pair = Pair::new();
    let payment = pair.payment(&pool, Uuid::now_v7()).await;
    const GONE: &str = "DELETE FROM finance.intercompany_refunds;";

    for (first, first_side, last, last_side) in [
        (pair.farm, FARM_SIDE_GONE, pair.card, CARD_SIDE_GONE),
        (pair.card, CARD_SIDE_GONE, pair.farm, FARM_SIDE_GONE),
    ] {
        let mut tx = pool.begin().await.unwrap();
        run(&mut tx, &pair.refund(payment)).await.unwrap();
        run(&mut tx, &purging(first)).await.unwrap();
        for sql in [last_side, GONE] {
            let refused = refusal(&mut tx, sql).await;
            assert!(refused.contains("append_only"), "{refused}");
        }
        run(&mut tx, first_side).await.unwrap();
        let refused = refusal(&mut tx, GONE).await;
        assert!(refused.contains("append_only"), "{refused}");

        run(&mut tx, &purging(last)).await.unwrap();
        run(&mut tx, GONE).await.unwrap();
    }
}
