use std::time::Duration;

use sqlx::{AssertSqlSafe, PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::testing::migrate;

const CLOSED: &str = "SC001";
const APPEND_ONLY: &str = "SC002";
const MISMATCH: &str = "SC003";

type Outcome = Result<(), sqlx::Error>;

fn id(suffix: &str) -> Uuid {
    format!("00000000-0000-0000-0000-{suffix:0>12}")
        .parse()
        .unwrap()
}

fn company() -> Uuid {
    id("c1")
}

fn bill(month: u32) -> Uuid {
    id(&format!("b{month}"))
}

async fn run(conn: &mut PgConnection, sql: impl Into<String>) -> Outcome {
    sqlx::raw_sql(AssertSqlSafe(sql.into()))
        .execute(conn)
        .await
        .map(drop)
}

async fn settle(conn: &mut PgConnection) -> Outcome {
    run(
        conn,
        "SET CONSTRAINTS ALL IMMEDIATE; SET CONSTRAINTS ALL DEFERRED;",
    )
    .await
}

async fn settled(conn: &mut PgConnection, sql: impl Into<String>) -> Outcome {
    run(conn, sql).await?;
    settle(conn).await
}

#[track_caller]
fn assert_refused(outcome: Outcome, state: &str, message: &str) {
    let error = outcome.expect_err("the database accepted it");
    let error = error.as_database_error().unwrap();
    assert_eq!(
        (error.code().as_deref(), error.message()),
        (Some(state), message)
    );
}

struct Line<'a> {
    id: &'a str,
    account: &'a str,
    direction: &'a str,
    amount: i64,
    on: &'a str,
    origin: &'a str,
    origin_id: &'a str,
}

fn transaction(line: Line<'_>) -> String {
    format!(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            origin_id, created_at)
         VALUES ('{}', '{}', '{}', '{}', {}, '{}', 'x', '{}', '{}', now());",
        id(line.id),
        company(),
        id(line.account),
        line.direction,
        line.amount,
        line.on,
        line.origin,
        id(line.origin_id),
    )
}

fn settlement(id: &str, account: &str, direction: &str, amount: i64, on: &str) -> String {
    transaction(Line {
        id,
        account,
        direction,
        amount,
        on,
        origin: "settlement",
        origin_id: "f1",
    })
}

fn entry(entry: &str, kind: &str, of: Option<&str>, parts: &[(u32, i64)]) -> String {
    let of = of.map_or("NULL".to_string(), |of| format!("'{}'", id(of)));
    let mut sql = format!(
        "INSERT INTO finance.card_entries (id, company_id, card_id, kind, transaction_id, created_at)
         VALUES ('{}', '{}', '{}', '{kind}', {of}, now());",
        id(entry),
        company(),
        id("d1"),
    );
    for (number, (month, amount)) in parts.iter().enumerate() {
        sql += &installment(entry, number + 1, *month, *amount);
    }
    sql
}

fn installment(entry: &str, number: usize, month: u32, amount: i64) -> String {
    format!(
        "INSERT INTO finance.card_installments (entry_id, number, company_id, bill_id, amount)
         VALUES ('{}', {number}, '{}', '{}', {amount});",
        id(entry),
        company(),
        bill(month),
    )
}

fn carry(parts: &[(u32, i64)]) -> String {
    let rows = entry("e9", "carry", None, &[])
        + &format!(
            "INSERT INTO finance.card_carries (entry_id, company_id, from_bill_id, amount)
             VALUES ('{}', '{}', '{}', 40000);",
            id("e9"),
            company(),
            bill(1),
        );
    parts
        .iter()
        .enumerate()
        .fold(rows, |sql, (number, (month, amount))| {
            sql + &installment("e9", number + 1, *month, *amount)
        })
}

fn payment_row(month: u32, amount: i64, on: &str, interest: Option<&str>) -> String {
    let interest = interest.map_or("NULL".to_string(), |interest| format!("'{}'", id(interest)));
    format!(
        "INSERT INTO finance.card_bill_payments
           (id, company_id, bill_id, amount, paid_on, bank_transaction_id, card_transaction_id,
            interest_transaction_id, created_at)
         VALUES ('{}', '{}', '{}', {amount}, '{on}', '{}', '{}', {interest}, now());",
        id("91"),
        company(),
        bill(month),
        id("81"),
        id("82"),
    )
}

fn sides(origin: &str, amount: i64, on: &str) -> String {
    [("81", "a1", "out"), ("82", "a2", "in")]
        .map(|(id, account, direction)| {
            transaction(Line {
                id,
                account,
                direction,
                amount,
                on,
                origin,
                origin_id: "91",
            })
        })
        .concat()
}

fn payment(amount: i64, on: &str) -> String {
    sides("card_bill", amount, on) + &payment_row(1, amount, on, None)
}

fn transfer_as_payment() -> String {
    sides("transfer", 40_000, "2026-02-05") + &payment_row(1, 40_000, "2026-02-05", None)
}

fn remove(transaction: &str) -> String {
    format!(
        "UPDATE finance.transactions SET deleted_at = now(), version = version + 1
         WHERE id = '{}';",
        id(transaction)
    )
}

fn undo_payment() -> String {
    remove("81") + &remove("82") + "UPDATE finance.card_bill_payments SET reversed_at = now();"
}

fn set(transaction: &str, change: &str) -> String {
    format!(
        "UPDATE finance.transactions SET {change} WHERE id = '{}';",
        id(transaction)
    )
}

fn close_as(month: u32, figure: i64, source: &str) -> String {
    format!(
        "INSERT INTO finance.account_period_closes
           (id, company_id, account_id, month, closed_by, closed_at, system_balance,
            compared_balance, compared_source, matched_lines)
         VALUES (gen_random_uuid(), '{}', '{}', '2026-0{month}-01', gen_random_uuid(), now(),
                 {figure}, {figure}, '{source}', 0);",
        company(),
        id("a2"),
    )
}

fn close(month: u32, figure: i64) -> String {
    close_as(month, figure, "bill")
}

fn purchase() -> String {
    settlement("71", "a2", "out", 120_000, "2026-01-20")
        + &entry(
            "e1",
            "purchase",
            Some("71"),
            &[(1, 40_000), (2, 40_000), (3, 40_000)],
        )
}

fn purging(company_id: Uuid) -> String {
    format!(
        "SELECT set_config('finance.purging_company', '{company_id}:' || txid_current(), true);"
    )
}

async fn seed(pool: &PgPool) {
    migrate(pool).await;
    let company = company();
    let (bank, card_account, other_bank, card) = (id("a1"), id("a2"), id("a3"), id("d1"));
    let mut sql = format!(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ('{bank}', '{company}', 'Banco', 'bank', 1000000, '2026-01-01', now()),
                ('{card_account}', '{company}', 'Cartão', 'card', 0, '2026-01-01', now()),
                ('{other_bank}', '{company}', 'Outro banco', 'bank', 0, '2026-01-01', now());
         INSERT INTO finance.cards
           (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
         VALUES ('{card}', '{company}', 'credit', 'Bandeira', '0000', '{bank}', now());
         INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
         VALUES ('{card}', '{company}', '{card_account}', '2026-01-01');"
    );
    for month in 1..=5 {
        sql += &format!(
            "INSERT INTO finance.card_bills
               (id, company_id, card_id, month, closes_on, due_on, created_at)
             VALUES ('{}', '{company}', '{card}', '2026-0{month}-01', '2026-0{month}-25',
                     '2026-0{}-05', now());",
            bill(month),
            month + 1,
        );
    }
    run(&mut pool.acquire().await.unwrap(), sql).await.unwrap();
}

async fn started(pool: &PgPool) -> Transaction<'static, Postgres> {
    seed(pool).await;
    pool.begin().await.unwrap()
}

async fn refuse(tx: &mut Transaction<'static, Postgres>, sql: String, state: &str, message: &str) {
    run(tx, "SAVEPOINT attempt").await.unwrap();
    let outcome = settled(tx, sql.clone()).await;
    assert!(outcome.is_err(), "the database accepted: {sql}");
    assert_refused(outcome, state, message);
    run(tx, "ROLLBACK TO SAVEPOINT attempt").await.unwrap();
}

async fn accept(tx: &mut Transaction<'static, Postgres>, sql: String) {
    run(tx, "SAVEPOINT attempt").await.unwrap();
    if let Err(error) = settled(tx, sql.clone()).await {
        panic!("{error}: {sql}");
    }
    run(tx, "ROLLBACK TO SAVEPOINT attempt").await.unwrap();
}

async fn keep(tx: &mut Transaction<'static, Postgres>, sql: String) {
    settled(tx, sql).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_purchase_its_payment_and_their_undoing_pass(pool: PgPool) {
    let mut tx = started(&pool).await;

    keep(&mut tx, purchase()).await;
    keep(&mut tx, payment(40_000, "2026-02-05")).await;
    keep(&mut tx, undo_payment()).await;
    keep(
        &mut tx,
        remove("71") + "UPDATE finance.card_entries SET reversed_at = now();",
    )
    .await;

    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_transaction_on_the_card_needs_exactly_one_live_use(pool: PgPool) {
    let mut tx = started(&pool).await;
    let loose = settlement("72", "a2", "out", 5, "2026-01-21");
    let missing = (MISMATCH, "card_entry_missing");

    refuse(&mut tx, loose.clone(), missing.0, missing.1).await;
    refuse(
        &mut tx,
        loose.clone() + &entry("e2", "purchase", Some("72"), &[(1, 4)]),
        missing.0,
        missing.1,
    )
    .await;
    refuse(
        &mut tx,
        loose + &entry("e2", "purchase", Some("72"), &[]),
        missing.0,
        missing.1,
    )
    .await;
    refuse(
        &mut tx,
        sides("card_bill", 5, "2026-01-21"),
        missing.0,
        missing.1,
    )
    .await;
    accept(&mut tx, settlement("72", "a1", "out", 5, "2026-01-21")).await;
    keep(&mut tx, settlement("72", "a1", "out", 5, "2026-01-21")).await;
    refuse(
        &mut tx,
        set("72", &format!("account_id = '{}'", id("a2"))),
        missing.0,
        missing.1,
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn a_purchase_and_its_entry_do_not_part(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;

    for change in [
        set("71", &format!("account_id = '{}'", id("a1"))),
        set("71", "amount = 1"),
        set("71", "direction = 'in'"),
        remove("71"),
        "UPDATE finance.card_entries SET reversed_at = now();".to_string(),
    ] {
        refuse(&mut tx, change, MISMATCH, "card_entry_missing").await;
    }
    refuse(
        &mut tx,
        installment("e1", 4, 4, 5),
        MISMATCH,
        "card_entry_sum",
    )
    .await;
    accept(&mut tx, set("71", "description = 'y'")).await;
}

#[sqlx::test(migrations = false)]
async fn both_sides_of_a_payment_stay_equal_to_it(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;

    for paid in [payment(40_000, "2026-02-05"), transfer_as_payment()] {
        run(&mut tx, "SAVEPOINT paid").await.unwrap();
        keep(&mut tx, paid).await;
        for side in ["81", "82"] {
            for change in ["amount = 1", "occurred_on = '2026-02-06'"] {
                refuse(&mut tx, set(side, change), MISMATCH, "card_entry_missing").await;
            }
            refuse(&mut tx, remove(side), MISMATCH, "card_entry_missing").await;
        }
        refuse(
            &mut tx,
            "UPDATE finance.card_bill_payments SET reversed_at = now();".to_string(),
            MISMATCH,
            "card_entry_missing",
        )
        .await;
        accept(&mut tx, undo_payment()).await;
        run(&mut tx, "ROLLBACK TO SAVEPOINT paid").await.unwrap();
    }
}

async fn paid_with_interest(pool: &PgPool) -> Transaction<'static, Postgres> {
    let mut tx = started(pool).await;
    keep(&mut tx, purchase()).await;
    keep(
        &mut tx,
        settlement("83", "a1", "out", 2_000, "2026-02-05")
            + &sides("card_bill", 40_000, "2026-02-05")
            + &payment_row(1, 40_000, "2026-02-05", Some("83")),
    )
    .await;
    tx
}

#[sqlx::test(migrations = false)]
async fn the_interest_stays_while_its_payment_stands(pool: PgPool) {
    let mut tx = paid_with_interest(&pool).await;

    refuse(&mut tx, remove("83"), MISMATCH, "card_entry_missing").await;
}

#[sqlx::test(migrations = false)]
async fn a_payment_does_not_take_an_interest_already_removed(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;
    keep(&mut tx, settlement("83", "a1", "out", 2_000, "2026-02-05")).await;
    let paid = sides("card_bill", 40_000, "2026-02-05")
        + &payment_row(1, 40_000, "2026-02-05", Some("83"));

    accept(&mut tx, paid.clone()).await;
    keep(&mut tx, remove("83")).await;
    refuse(&mut tx, paid, MISMATCH, "card_entry_missing").await;
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_its_interest_are_undone_in_one_commit(pool: PgPool) {
    let mut tx = paid_with_interest(&pool).await;

    keep(&mut tx, remove("83") + &undo_payment()).await;

    tx.commit().await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn the_rest_of_a_bill_adds_up(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;

    accept(&mut tx, carry(&[(2, 20_000), (3, 20_000)])).await;
    refuse(&mut tx, carry(&[(2, 20_000)]), MISMATCH, "card_entry_sum").await;
    refuse(
        &mut tx,
        entry("e9", "carry", None, &[(2, 20_000)]),
        MISMATCH,
        "card_entry_sum",
    )
    .await;
    refuse(
        &mut tx,
        format!(
            "INSERT INTO finance.card_carries (entry_id, company_id, from_bill_id, amount)
             VALUES ('{}', '{}', '{}', 5);",
            id("e1"),
            company(),
            bill(1)
        ),
        MISMATCH,
        "card_mismatch",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_rows_refuse_another_card_another_account_and_the_wrong_side(pool: PgPool) {
    let mut tx = started(&pool).await;
    let (company, card, account) = (company(), id("d2"), id("a4"));
    keep(
        &mut tx,
        format!(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ('{account}', '{company}', 'Cartão 2', 'card', 0, '2026-01-01', now());
             INSERT INTO finance.cards
               (id, company_id, kind, brand, last_digits, bank_account_id, created_at)
             VALUES ('{card}', '{company}', 'credit', 'Bandeira', '0000', '{}', now());
             INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
             VALUES ('{card}', '{company}', '{account}', '2026-01-01');
             INSERT INTO finance.card_bills
               (id, company_id, card_id, month, closes_on, due_on, created_at)
             VALUES ('{}', '{company}', '{card}', '2026-01-01', '2026-01-25', '2026-02-05', now());",
            id("a1"),
            bill(9),
        ),
    )
    .await;
    keep(&mut tx, purchase()).await;
    let mismatch = (MISMATCH, "card_mismatch");

    for wrong in [
        settlement("72", "a1", "out", 5, "2026-01-21")
            + &entry("e2", "purchase", Some("72"), &[(1, 5)]),
        settlement("72", "a4", "out", 5, "2026-01-21")
            + &entry("e2", "purchase", Some("72"), &[(1, 5)]),
        settlement("72", "a2", "out", 5, "2026-01-21")
            + &entry("e2", "purchase", Some("72"), &[(9, 5)]),
        format!(
            "UPDATE finance.card_installments SET bill_id = '{}' WHERE number = 1;",
            bill(9)
        ),
        sides("card_bill", 5, "2026-02-05") + &payment_row(9, 5, "2026-02-05", None),
        settlement("83", "a3", "out", 5, "2026-02-05")
            + &sides("card_bill", 5, "2026-02-05")
            + &payment_row(1, 5, "2026-02-05", Some("83")),
        settlement("83", "a1", "in", 5, "2026-02-05")
            + &sides("card_bill", 5, "2026-02-05")
            + &payment_row(1, 5, "2026-02-05", Some("83")),
    ] {
        refuse(&mut tx, wrong, mismatch.0, mismatch.1).await;
    }
    accept(
        &mut tx,
        settlement("83", "a1", "out", 5, "2026-02-05")
            + &sides("card_bill", 5, "2026-02-05")
            + &payment_row(1, 5, "2026-02-05", Some("83")),
    )
    .await;
    keep(
        &mut tx,
        remove("71") + "UPDATE finance.card_entries SET reversed_at = now();",
    )
    .await;
    refuse(&mut tx, installment("e1", 4, 4, 5), mismatch.0, mismatch.1).await;
}

#[sqlx::test(migrations = false)]
async fn the_rows_refuse_another_company(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;
    let theirs = id("c2");

    for (sql, constraint) in [
        (
            format!(
                "INSERT INTO finance.credit_card_terms
                   (card_id, company_id, from_month, closing_day, due_day)
                 VALUES ('{}', '{theirs}', '2026-01-01', 25, 5);",
                id("d1")
            ),
            "credit_card_terms_card_fkey",
        ),
        (
            format!(
                "INSERT INTO finance.card_bills
                   (id, company_id, card_id, month, closes_on, due_on, created_at)
                 VALUES (gen_random_uuid(), '{theirs}', '{}', '2026-06-01', '2026-06-25',
                         '2026-07-05', now());",
                id("d1")
            ),
            "card_bills_card_fkey",
        ),
        (
            format!(
                "INSERT INTO finance.card_entries (id, company_id, card_id, kind, created_at)
                 VALUES (gen_random_uuid(), '{theirs}', '{}', 'opening', now());",
                id("d1")
            ),
            "card_entries_card_fkey",
        ),
        (
            format!(
                "INSERT INTO finance.card_installments
                   (entry_id, number, company_id, bill_id, amount)
                 VALUES ('{}', 4, '{theirs}', '{}', 5);",
                id("e1"),
                bill(4)
            ),
            "card_installments_entry_fkey",
        ),
    ] {
        run(&mut tx, "SAVEPOINT attempt").await.unwrap();
        let error = run(&mut tx, sql.clone()).await.unwrap_err();
        assert_eq!(
            error
                .as_database_error()
                .and_then(|error| error.constraint()),
            Some(constraint),
            "{sql}"
        );
        run(&mut tx, "ROLLBACK TO SAVEPOINT attempt").await.unwrap();
    }
    refuse(
        &mut tx,
        sides("card_bill", 5, "2026-02-05")
            + &payment_row(1, 5, "2026-02-05", None)
                .replace(&company().to_string(), &theirs.to_string()),
        MISMATCH,
        "card_mismatch",
    )
    .await;
}

async fn refuse_by(tx: &mut Transaction<'static, Postgres>, sql: String, constraint: &str) {
    run(tx, "SAVEPOINT attempt").await.unwrap();
    let outcome = run(tx, sql.clone()).await;
    let error = outcome.expect_err(&format!("the database accepted: {sql}"));
    assert_eq!(
        error
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some(constraint),
        "{sql}"
    );
    run(tx, "ROLLBACK TO SAVEPOINT attempt").await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn only_a_credit_card_on_a_card_account_has_bills(pool: PgPool) {
    let mut tx = started(&pool).await;
    let (company, bank) = (company(), id("a1"));
    let (debit, credit, card_account) = (id("d3"), id("d4"), id("a5"));
    keep(
        &mut tx,
        format!(
            "INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ('{card_account}', '{company}', 'Cartão 3', 'card', 0, '2026-01-01', now());
             INSERT INTO finance.cards
               (id, company_id, kind, name, brand, last_digits, bank_account_id, created_at)
             VALUES ('{debit}', '{company}', 'debit', 'Débito', 'Bandeira', '0000', '{bank}', now()),
                    ('{credit}', '{company}', 'credit', NULL, 'Bandeira', '0000', '{bank}', now());"
        ),
    )
    .await;
    let bills = |card: Uuid, account: Uuid| {
        format!(
            "INSERT INTO finance.credit_cards (card_id, company_id, account_id, controlled_from)
             VALUES ('{card}', '{company}', '{account}', '2026-01-01');"
        )
    };

    refuse_by(
        &mut tx,
        bills(debit, card_account),
        "credit_cards_card_fkey",
    )
    .await;
    refuse_by(&mut tx, bills(credit, bank), "credit_cards_account_fkey").await;
    accept(&mut tx, bills(credit, card_account)).await;
}

#[sqlx::test(migrations = false)]
async fn the_kinds_of_a_card_with_bills_never_change(pool: PgPool) {
    let mut tx = started(&pool).await;
    let (card, account) = (id("d1"), id("a2"));

    refuse_by(
        &mut tx,
        format!("UPDATE finance.cards SET kind = 'debit', name = 'x' WHERE id = '{card}';"),
        "credit_cards_card_fkey",
    )
    .await;
    for kind in ["bank", "cash"] {
        refuse_by(
            &mut tx,
            format!("UPDATE finance.accounts SET kind = '{kind}' WHERE id = '{account}';"),
            "credit_cards_account_fkey",
        )
        .await;
    }
    accept(
        &mut tx,
        format!("UPDATE finance.accounts SET name = 'Outro nome' WHERE id = '{account}';"),
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn a_payment_and_its_undoing_pass_with_the_cards_month_closed(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;
    keep(&mut tx, close(1, 40_000) + &close(2, 40_000)).await;

    accept(&mut tx, payment(40_000, "2026-02-05")).await;
    accept(&mut tx, payment(40_000, "2026-02-05") + &undo_payment()).await;
    keep(&mut tx, payment(40_000, "2026-02-05")).await;
    for change in ["amount = 1", "occurred_on = '2026-02-06'"] {
        refuse(&mut tx, set("82", change), CLOSED, "period_closed").await;
    }
    refuse(
        &mut tx,
        set("82", "deleted_at = now(), description = 'y'"),
        CLOSED,
        "period_closed",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn a_transfer_used_as_a_payment_is_undone_with_the_cards_month_closed(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase() + &transfer_as_payment()).await;
    keep(&mut tx, close(2, 40_000)).await;

    accept(&mut tx, undo_payment()).await;
}

#[sqlx::test(migrations = false)]
async fn a_payment_into_the_banks_closed_month_is_refused(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;
    keep(
        &mut tx,
        close_as(2, 0, "typed").replace(&id("a2").to_string(), &id("a1").to_string()),
    )
    .await;

    refuse(
        &mut tx,
        payment(40_000, "2026-02-05"),
        CLOSED,
        "period_closed",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn only_the_entry_of_a_payment_passes_in_a_closed_month(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, close(1, 0)).await;

    for origin in ["card_bill", "transfer", "settlement"] {
        refuse(
            &mut tx,
            transaction(Line {
                id: "72",
                account: "a2",
                direction: "out",
                amount: 5,
                on: "2026-01-21",
                origin,
                origin_id: "99",
            }),
            CLOSED,
            "period_closed",
        )
        .await;
    }
    refuse(
        &mut tx,
        settlement("72", "a2", "in", 5, "2026-01-21"),
        CLOSED,
        "period_closed",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn nothing_enters_leaves_or_moves_in_a_closed_bill(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase()).await;
    keep(&mut tx, close(1, 40_000)).await;
    let refused = (CLOSED, "period_closed");

    refuse(
        &mut tx,
        settlement("72", "a2", "out", 5, "2026-02-21")
            + &entry("e2", "purchase", Some("72"), &[(1, 5)]),
        refused.0,
        refused.1,
    )
    .await;
    for (number, month) in [(2, 1), (1, 2)] {
        refuse(
            &mut tx,
            format!(
                "UPDATE finance.card_installments SET bill_id = '{}' WHERE number = {number};",
                bill(month)
            ),
            refused.0,
            refused.1,
        )
        .await;
    }
    refuse(
        &mut tx,
        "UPDATE finance.card_entries SET reversed_at = now();".to_string(),
        refused.0,
        refused.1,
    )
    .await;
    accept(
        &mut tx,
        format!(
            "UPDATE finance.card_installments SET bill_id = '{}' WHERE number = 2;",
            bill(3)
        ),
    )
    .await;
    accept(&mut tx, carry(&[(2, 20_000), (3, 20_000)])).await;
}

#[sqlx::test(migrations = false)]
async fn a_month_closed_by_counted_balance_or_reopened_holds_no_bill(pool: PgPool) {
    let mut tx = started(&pool).await;
    let opening = entry("e2", "opening", None, &[(1, 90_000)]);

    accept(&mut tx, close_as(1, 0, "counted") + &opening).await;
    refuse(&mut tx, close(1, 0) + &opening, CLOSED, "period_closed").await;
    accept(
        &mut tx,
        close(1, 0)
            + "UPDATE finance.account_period_closes
               SET reopened_by = gen_random_uuid(), reopened_at = now(),
                   reopen_reason = 'Compra esquecida', reopen_cause = 'account';"
            + &opening,
    )
    .await;
}

fn credit_of_ten_thousand_after_a_payment() -> String {
    settlement("72", "a2", "out", 10_000, "2026-01-05")
        + &entry("e2", "purchase", Some("72"), &[(1, 10_000)])
        + &payment(10_000, "2026-01-10")
        + &settlement("73", "a2", "in", 10_000, "2026-01-15")
        + &entry("e3", "credit", Some("73"), &[(1, -10_000)])
        + &settlement("74", "a2", "out", 50_000, "2026-02-10")
        + &entry("e4", "purchase", Some("74"), &[(2, 50_000)])
}

#[sqlx::test(migrations = false)]
async fn the_credit_of_a_closed_bill_does_not_change(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, credit_of_ten_thousand_after_a_payment()).await;

    accept(&mut tx, undo_payment()).await;
    keep(&mut tx, close(2, 40_000)).await;
    refuse(&mut tx, undo_payment(), CLOSED, "period_closed").await;
    keep(
        &mut tx,
        "UPDATE finance.account_period_closes
         SET reopened_by = gen_random_uuid(), reopened_at = now(),
             reopen_reason = 'Pagamento desfeito', reopen_cause = 'account';"
            .to_string(),
    )
    .await;
    accept(&mut tx, undo_payment()).await;
}

async fn figures(tx: &mut Transaction<'static, Postgres>) -> Vec<(i64, i64, i64, i64, i64, i64)> {
    sqlx::query_as(
        "SELECT total, paid, taken, credit_in, credit_out, open_amount
         FROM finance.card_bill_figures($1)",
    )
    .bind(id("d1"))
    .fetch_all(&mut **tx)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_figures_pass_the_credit_on_and_take_the_rest_out(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(
        &mut tx,
        entry(
            "e2",
            "opening",
            None,
            &[(1, 40_000), (2, -10_000), (3, 4_000), (4, 20_000)],
        ),
    )
    .await;

    assert_eq!(
        figures(&mut tx).await,
        [
            (40_000, 0, 0, 0, 0, 40_000),
            (-10_000, 0, 0, 0, 10_000, 0),
            (4_000, 0, 0, 10_000, 6_000, 0),
            (20_000, 0, 0, 6_000, 0, 14_000),
            (0, 0, 0, 0, 0, 0),
        ]
    );
    keep(&mut tx, carry(&[(2, 13_334), (3, 13_333), (4, 13_333)])).await;
    assert_eq!(
        figures(&mut tx).await,
        [
            (40_000, 0, 40_000, 0, 0, 0),
            (3_334, 0, 0, 0, 0, 3_334),
            (17_333, 0, 0, 0, 0, 17_333),
            (33_333, 0, 0, 0, 0, 33_333),
            (0, 0, 0, 0, 0, 0),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_bill_without_a_purchase_keeps_the_credit_and_the_payments_count_once(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, credit_of_ten_thousand_after_a_payment()).await;

    assert_eq!(
        figures(&mut tx).await[..3],
        [
            (0, 10_000, 0, 0, 10_000, 0),
            (50_000, 0, 0, 10_000, 0, 40_000),
            (0, 0, 0, 0, 0, 0),
        ]
    );
    keep(&mut tx, undo_payment()).await;
    assert_eq!(
        figures(&mut tx).await[..2],
        [(0, 0, 0, 0, 0, 0), (50_000, 0, 0, 0, 0, 50_000)]
    );
}

async fn before_the_start(tx: &mut Transaction<'static, Postgres>) {
    run(
        tx,
        "ALTER TABLE finance.transactions DISABLE TRIGGER USER;".to_string()
            + &settlement("72", "a2", "out", 5, "2025-12-31")
            + "ALTER TABLE finance.transactions ENABLE TRIGGER USER;",
    )
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn nothing_before_the_cards_start_is_created_corrected_or_removed(pool: PgPool) {
    let mut tx = started(&pool).await;
    let refused = (MISMATCH, "card_before_start");

    refuse(
        &mut tx,
        settlement("72", "a2", "out", 5, "2025-12-31"),
        refused.0,
        refused.1,
    )
    .await;
    accept(&mut tx, settlement("72", "a1", "out", 5, "2025-12-31")).await;
    before_the_start(&mut tx).await;
    let to_the_bank = format!("account_id = '{}'", id("a1"));
    for change in [
        "amount = 6",
        "direction = 'in'",
        "occurred_on = '2026-01-20'",
        "deleted_at = now()",
        &to_the_bank,
    ] {
        refuse(&mut tx, set("72", change), refused.0, refused.1).await;
    }
    refuse(
        &mut tx,
        format!(
            "DELETE FROM finance.transactions WHERE id = '{}';",
            id("72")
        ),
        refused.0,
        refused.1,
    )
    .await;
    for change in [
        "description = 'y'",
        "planting_id = gen_random_uuid()",
        "category_id = NULL",
    ] {
        accept(&mut tx, set("72", change)).await;
    }
    keep(&mut tx, close_as(1, 0, "counted")).await;
    refuse(
        &mut tx,
        set("72", "planting_id = gen_random_uuid()"),
        CLOSED,
        "period_closed",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_rows_only_change_in_their_own_columns(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(
        &mut tx,
        purchase()
            + &payment(40_000, "2026-02-05")
            + &carry(&[(2, 20_000), (3, 20_000)])
            + &format!(
                "INSERT INTO finance.credit_card_terms
                   (card_id, company_id, from_month, closing_day, due_day)
                 VALUES ('{}', '{}', '2026-01-01', 25, 5);",
                id("d1"),
                company()
            ),
    )
    .await;

    for change in [
        "credit_cards SET controlled_from = '2026-02-01'",
        "credit_cards SET account_id = gen_random_uuid()",
        "credit_card_terms SET from_month = '2030-01-01'",
        "credit_card_terms SET closing_day = 20",
        "card_bills SET month = '2026-06-01' WHERE month = '2026-05-01'",
        "card_bills SET closes_on = '2026-01-20' WHERE month = '2026-01-01'",
        "card_entries SET kind = 'charge' WHERE kind = 'purchase'",
        "card_entries SET transaction_id = NULL WHERE kind = 'purchase'",
        "card_installments SET amount = 1 WHERE number = 1",
        "card_carries SET amount = 1",
        "card_bill_payments SET amount = 1",
        "card_bill_payments SET paid_on = '2026-02-06'",
    ] {
        refuse(
            &mut tx,
            format!("UPDATE finance.{change};"),
            APPEND_ONLY,
            "append_only",
        )
        .await;
    }
    for change in [
        "credit_cards SET limit_amount = 5",
        "card_entries SET shift = 1 WHERE kind = 'purchase'",
    ] {
        accept(&mut tx, format!("UPDATE finance.{change};")).await;
    }
}

#[sqlx::test(migrations = false)]
async fn a_reversed_row_never_changes_again(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(&mut tx, purchase() + &payment(40_000, "2026-02-05")).await;
    keep(&mut tx, undo_payment()).await;
    keep(
        &mut tx,
        remove("71") + "UPDATE finance.card_entries SET reversed_at = now();",
    )
    .await;

    for change in [
        "card_entries SET reversed_at = NULL",
        "card_entries SET shift = 1",
        "card_bill_payments SET reversed_at = NULL",
        "card_bill_payments SET reversed_at = now() + interval '1 day'",
    ] {
        refuse(
            &mut tx,
            format!("UPDATE finance.{change};"),
            APPEND_ONLY,
            "append_only",
        )
        .await;
    }
    refuse(
        &mut tx,
        format!(
            "UPDATE finance.card_installments SET bill_id = '{}' WHERE number = 1;",
            bill(4)
        ),
        APPEND_ONLY,
        "append_only",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn future_days_change_and_the_current_month_does_not(pool: PgPool) {
    let mut tx = started(&pool).await;
    let today = "(now() AT TIME ZONE 'America/Sao_Paulo')::date";
    let month = format!("date_trunc('month', {today})");
    let (card, company) = (id("d1"), company());
    keep(
        &mut tx,
        format!(
            "INSERT INTO finance.credit_card_terms
               (card_id, company_id, from_month, closing_day, due_day)
             SELECT '{card}', '{company}', {month} + make_interval(months => n), 25, 5
             FROM generate_series(0, 1) n;
             INSERT INTO finance.card_bills
               (id, company_id, card_id, month, closes_on, due_on, created_at)
             SELECT gen_random_uuid(), '{company}', '{card}', m, m + interval '19 days',
                    m + interval '40 days', now()
             FROM (SELECT {month} + interval '2 months' AS m) future;"
        ),
    )
    .await;
    let terms = |ahead: u32| {
        format!(
            "UPDATE finance.credit_card_terms SET closing_day = 10, due_day = 20
             WHERE from_month = {month} + make_interval(months => {ahead});"
        )
    };

    accept(&mut tx, terms(1)).await;
    refuse(&mut tx, terms(0), APPEND_ONLY, "append_only").await;
    accept(
        &mut tx,
        format!(
            "UPDATE finance.card_bills SET closes_on = closes_on + 2, due_on = due_on + 2
             WHERE closes_on > {today};"
        ),
    )
    .await;
    refuse(
        &mut tx,
        "UPDATE finance.card_bills SET due_on = due_on + 1 WHERE month = '2026-01-01';".to_string(),
        APPEND_ONLY,
        "append_only",
    )
    .await;
}

const LEAF_FIRST: [&str; 7] = [
    "card_bill_payments",
    "card_carries",
    "card_installments",
    "card_entries",
    "card_bills",
    "credit_card_terms",
    "credit_cards",
];

#[sqlx::test(migrations = false)]
async fn only_the_companys_purge_deletes_and_truncate_never_passes(pool: PgPool) {
    let mut tx = started(&pool).await;
    keep(
        &mut tx,
        purchase()
            + &payment(40_000, "2026-02-05")
            + &carry(&[(2, 20_000), (3, 20_000)])
            + &format!(
                "INSERT INTO finance.credit_card_terms
                   (card_id, company_id, from_month, closing_day, due_day)
                 VALUES ('{}', '{}', '2026-01-01', 25, 5);",
                id("d1"),
                company()
            ),
    )
    .await;
    keep(&mut tx, close(1, 40_000)).await;

    for table in LEAF_FIRST {
        refuse(
            &mut tx,
            purging(id("c2")) + &format!("DELETE FROM finance.{table};"),
            APPEND_ONLY,
            "append_only",
        )
        .await;
        refuse(
            &mut tx,
            format!("TRUNCATE finance.{table} CASCADE;"),
            APPEND_ONLY,
            "append_only",
        )
        .await;
    }
    let deletes = LEAF_FIRST.map(|table| format!("DELETE FROM finance.{table};"));
    accept(
        &mut tx,
        purging(company()) + &deletes.concat() + "DELETE FROM finance.transactions;",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn a_late_purchase_waits_for_the_closing_of_its_bill_and_is_refused(pool: PgPool) {
    seed(&pool).await;
    let mut closing = pool.begin().await.unwrap();
    run(
        &mut closing,
        format!(
            "SELECT pg_advisory_xact_lock(
               hashtextextended(finance.period_key('{}', '2026-01-01'), 0));",
            company()
        ) + &close(1, 0),
    )
    .await
    .unwrap();
    let late = tokio::spawn({
        let pool = pool.clone();
        async move {
            let mut tx = pool.begin().await.unwrap();
            settled(
                &mut tx,
                settlement("72", "a2", "out", 5, "2026-02-21")
                    + &entry("e2", "purchase", Some("72"), &[(1, 5)]),
            )
            .await?;
            tx.commit().await
        }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!late.is_finished());

    closing.commit().await.unwrap();

    assert_refused(late.await.unwrap(), CLOSED, "period_closed");
}

fn refund(origin: &str, origin_id: Uuid, company_id: Uuid) -> String {
    format!(
        "INSERT INTO finance.expense_refunds
           (id, company_id, origin, origin_id, amount, refunded_on, created_at)
         VALUES (gen_random_uuid(), '{company_id}', '{origin}', '{origin_id}', 5, '2026-01-28',
                 now());"
    )
}

#[sqlx::test(migrations = false)]
async fn a_refund_points_at_an_expense_of_its_company_and_only_ends(pool: PgPool) {
    let mut tx = started(&pool).await;
    let category = |name: &str, kind: &str, id: Uuid| {
        format!(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{id}', '{}', '{name}', '{kind}', now());",
            company()
        )
    };
    keep(
        &mut tx,
        category("Despesa Exemplo", "expense", id("91"))
            + &category("Receita Exemplo", "income", id("92")),
    )
    .await;

    accept(&mut tx, refund("category", id("91"), company())).await;
    for (origin, origin_id, company_id) in [
        ("category", id("92"), company()),
        ("category", id("91"), id("c2")),
        ("settlement", id("99"), company()),
        ("transaction", id("99"), company()),
    ] {
        refuse(
            &mut tx,
            refund(origin, origin_id, company_id),
            MISMATCH,
            "card_mismatch",
        )
        .await;
    }

    keep(&mut tx, refund("category", id("91"), company())).await;
    for change in [
        "UPDATE finance.expense_refunds SET amount = 6;",
        "UPDATE finance.expense_refunds SET refunded_on = '2026-02-28';",
        "DELETE FROM finance.expense_refunds;",
        "TRUNCATE finance.expense_refunds;",
    ] {
        refuse(&mut tx, change.to_string(), APPEND_ONLY, "append_only").await;
    }
    keep(
        &mut tx,
        "UPDATE finance.expense_refunds SET reversed_at = now();".to_string(),
    )
    .await;
    refuse(
        &mut tx,
        "UPDATE finance.expense_refunds SET reversed_at = NULL;".to_string(),
        APPEND_ONLY,
        "append_only",
    )
    .await;
    accept(
        &mut tx,
        purging(company()) + "DELETE FROM finance.expense_refunds;",
    )
    .await;
}

#[sqlx::test(migrations = false)]
async fn the_refunds_table_goes_back_only_while_it_is_empty(pool: PgPool) {
    const DOWN: &str =
        include_str!("../../../migrations/20261226100300_add_expense_refunds.down.sql");
    const UP: &str = include_str!("../../../migrations/20261226100300_add_expense_refunds.up.sql");
    let mut tx = started(&pool).await;
    const LATER_VIEW_DOWN: &str = include_str!(
        "../../../migrations/20261226100800_restrict_bills_with_intercompany_payroll.down.sql"
    );
    let view = "SELECT pg_get_viewdef('finance.restricted_documents'::regclass)";
    keep(&mut tx, LATER_VIEW_DOWN.to_string()).await;
    let before: String = sqlx::query_scalar(view).fetch_one(&mut *tx).await.unwrap();
    keep(&mut tx, DOWN.to_string()).await;
    let older: String = sqlx::query_scalar(view).fetch_one(&mut *tx).await.unwrap();
    assert!(!older.contains("expense_refunds"), "{older}");
    keep(&mut tx, UP.to_string()).await;
    let after: String = sqlx::query_scalar(view).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(after, before);
    keep(
        &mut tx,
        format!(
            "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{}', '{}', 'Despesa Exemplo', 'expense', now());",
            id("91"),
            company()
        ) + &refund("category", id("91"), company()),
    )
    .await;

    let refused = run(&mut tx, DOWN).await.unwrap_err();

    assert!(refused.to_string().contains("roll forward"), "{refused}");
}
