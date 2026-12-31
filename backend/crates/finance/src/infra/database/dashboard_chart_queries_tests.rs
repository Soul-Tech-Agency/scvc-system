use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Days, Duration, Months, NaiveDate, Utc};
use sqlx::PgPool;
use uuid::Uuid;

use super::dashboard_chart_queries::{
    AccountBalance, AccountMonth, AccountMonths, CategoryMonths, OpenByDue, OpenSchedule,
    PartnerAmount, find_account_balances, find_account_months, find_board_prices_by_month,
    find_bought_by_producer, find_categories_by_month, find_category_by_month,
    find_input_purchases_by_month, find_open_by_due, find_open_by_partner, find_paid_by_partner,
    find_payable_by_category, find_sold_by_buyer, find_totals_of_plantings, find_trades_by_month,
    find_withdrawn_by_month,
};
use super::dashboard_queries::{
    HarvestTradeTotals, InterestAndDiscountTotals, TradedTotals, find_account_balance_total,
    find_harvest_trade_totals, find_interest_and_discounts, find_title_totals,
};
use super::dashboard_queries_tests::{prepare, seed};
use super::expense_report_tests::{answer, mirror, rich};
use super::queries::find_board_prices_in_effect;
use super::repositories;
use super::testing::migrate;
use crate::application::usecases::account::list::{ListAccountsRequest, ListAccountsUseCase};
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::application::usecases::input_purchase::list::{
    ListInputPurchasesRequest, ListInputPurchasesUseCase,
};
use crate::application::usecases::purchase::list::{ListPurchasesRequest, ListPurchasesUseCase};
use crate::application::usecases::sale::list::{ListSalesRequest, ListSalesUseCase};
use crate::application::usecases::withdrawal::list::{
    ListWithdrawalsRequest, ListWithdrawalsUseCase,
};
use crate::enterprise::value_objects::calendar;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::infra::database::queries::{find_general_expenses, find_planting_expenses};

fn next_month(month: NaiveDate) -> NaiveDate {
    month.checked_add_months(Months::new(1)).unwrap()
}

fn month_of(day: NaiveDate) -> NaiveDate {
    use chrono::Datelike;
    day.with_day(1).unwrap()
}

fn window(months: u32) -> (NaiveDate, NaiveDate) {
    let until = next_month(month_of(calendar::today()));
    (
        until.checked_sub_months(Months::new(months)).unwrap(),
        until,
    )
}

async fn run(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_string()))
        .execute(pool)
        .await
        .unwrap();
}

async fn number(pool: &PgPool, sql: String) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn account_months(
    pool: &PgPool,
    company_id: Uuid,
    account_id: Option<Uuid>,
    from: NaiveDate,
    until: NaiveDate,
) -> Option<AccountMonths> {
    let mut conn = pool.acquire().await.unwrap();
    find_account_months(&mut conn, company_id, account_id, from, until)
        .await
        .unwrap()
        .ok()
}

async fn categories(
    pool: &PgPool,
    company_id: Uuid,
    kind: CategoryKind,
    from: &str,
    until: &str,
) -> Vec<CategoryMonths> {
    let mut conn = pool.acquire().await.unwrap();
    find_categories_by_month(&mut conn, company_id, kind, date(from), date(until))
        .await
        .unwrap()
}

async fn category(
    pool: &PgPool,
    company_id: Uuid,
    category_id: Uuid,
    from: &str,
    until: &str,
) -> Option<CategoryMonths> {
    let mut conn = pool.acquire().await.unwrap();
    find_category_by_month(&mut conn, company_id, category_id, date(from), date(until))
        .await
        .unwrap()
}

fn paid(category: &CategoryMonths, payroll: bool) -> i64 {
    category
        .amounts
        .iter()
        .filter(|amount| amount.payroll == payroll)
        .map(|amount| amount.amount)
        .sum()
}

async fn account(pool: &PgPool, company_id: Uuid, name: &str, opening: i64, on: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.accounts
           (id, company_id, name, kind, opening_balance, opening_on, created_at)
         VALUES ($1, $2, $3, 'cash', $4, $5, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(opening)
    .bind(date(on))
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn new_category(pool: &PgPool, company_id: Uuid, name: &str, kind: CategoryKind) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $2, $3, $4, now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(name)
    .bind(kind.as_str())
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn entry(
    pool: &PgPool,
    account: (Uuid, Uuid),
    direction: &str,
    amount: i64,
    on: &str,
    category_id: Uuid,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.transactions
           (id, company_id, account_id, direction, amount, occurred_on, description, origin,
            category_id, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, 'Lançamento', 'manual', $7, now())",
    )
    .bind(id)
    .bind(account.0)
    .bind(account.1)
    .bind(direction)
    .bind(amount)
    .bind(date(on))
    .bind(category_id)
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn transfer(pool: &PgPool, company_id: Uuid, from: Uuid, to: Uuid, amount: i64, on: &str) {
    let transfer_id = Uuid::now_v7();
    for (account_id, direction) in [(from, "out"), (to, "in")] {
        sqlx::query(
            "INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, 'Transferência', 'transfer', $7, now())",
        )
        .bind(Uuid::now_v7())
        .bind(company_id)
        .bind(account_id)
        .bind(direction)
        .bind(amount)
        .bind(date(on))
        .bind(transfer_id)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn title(
    pool: &PgPool,
    company_id: Uuid,
    kind: &str,
    category_id: Uuid,
    installments: &[(&str, i64, i64)],
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, created_at)
         VALUES ($1, $2, $3, $4, 'Conta', $5, 'manual', now())",
    )
    .bind(id)
    .bind(company_id)
    .bind(kind)
    .bind(Uuid::now_v7())
    .bind(category_id)
    .execute(pool)
    .await
    .unwrap();
    for (number, (due_on, amount, settled)) in (1_i16..).zip(installments) {
        sqlx::query(
            "INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(company_id)
        .bind(number)
        .bind(date(due_on))
        .bind(amount)
        .bind(settled)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

async fn pay(pool: &PgPool, company_id: Uuid, account_id: Uuid, title_id: Uuid, on: &str) {
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at)
         SELECT gen_random_uuid(), $1, $3, 1, $2, amount, 0, 0, $4, now()
         FROM finance.installments WHERE title_id = $3",
    )
    .bind(company_id)
    .bind(account_id)
    .bind(title_id)
    .bind(date(on))
    .execute(pool)
    .await
    .unwrap();
}

async fn pay_with(
    pool: &PgPool,
    account: (Uuid, Uuid),
    title_id: Uuid,
    (amount, interest, discount): (i64, i64, i64),
    on: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.settlements
           (id, company_id, title_id, installment_number, account_id, amount, interest, discount,
            settled_on, created_at)
         VALUES ($1, $2, $3, 1, $4, $5, $6, $7, $8, now())",
    )
    .bind(id)
    .bind(account.0)
    .bind(title_id)
    .bind(account.1)
    .bind(amount)
    .bind(interest)
    .bind(discount)
    .bind(date(on))
    .execute(pool)
    .await
    .unwrap();
    id
}

/// The checks ask an offset for its contract, its reason, and who did it: no reading here looks at
/// them.
async fn free_offsets(pool: &PgPool) {
    run(
        pool,
        "DO $$ DECLARE name text; BEGIN
           FOR name IN SELECT conname FROM pg_constraint
             WHERE conrelid = 'finance.offsets'::regclass AND contype = 'c'
           LOOP EXECUTE format('ALTER TABLE finance.offsets DROP CONSTRAINT %I', name);
           END LOOP; END $$",
    )
    .await;
}

async fn compensate(pool: &PgPool, company_id: Uuid, bill: Uuid, purpose: &str, amount: i64) {
    run(
        pool,
        &format!(
            "SET session_replication_role = replica;
             WITH offset_row AS (
               INSERT INTO finance.offsets
                 (id, company_id, contract_id, sale_id, amount, settled_on, created_at, purpose)
               VALUES (gen_random_uuid(), '{company_id}',
                       CASE WHEN '{purpose}' = 'barter' THEN gen_random_uuid() END,
                       CASE WHEN '{purpose}' = 'barter' THEN gen_random_uuid() END,
                       {amount}, '2026-03-20', now(), '{purpose}')
               RETURNING id)
             INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, offset_id)
             SELECT gen_random_uuid(), '{company_id}', '{bill}', 1, {amount}, 0, 0,
                    '2026-03-20', now(), 'offset', id FROM offset_row;
             SET session_replication_role = origin;"
        ),
    )
    .await;
}

struct Boa {
    company_id: Uuid,
    bank: Uuid,
    cash: Uuid,
    expense: Uuid,
}

async fn boa_safra(pool: &PgPool) -> Boa {
    migrate(pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(pool, company_id, "Banco", 9_800_000, "2026-06-01").await;
    let cash = account(pool, company_id, "Caixa", 200_000, "2026-06-01").await;
    let income = new_category(pool, company_id, "Receita", CategoryKind::Income).await;
    let expense = new_category(pool, company_id, "Despesa", CategoryKind::Expense).await;
    for (day, money_in, money_out) in [
        ("2026-06-01", 8_000_000, 5_000_000),
        ("2026-07-31", 6_000_000, 9_000_000),
        ("2026-09-01", 4_000_000, 15_500_000),
        ("2026-10-31", 12_000_000, 4_500_000),
        ("2026-11-26", 3_000_000, 2_000_000),
    ] {
        entry(pool, (company_id, bank), "in", money_in, day, income).await;
        entry(pool, (company_id, bank), "out", money_out, day, expense).await;
    }
    transfer(pool, company_id, bank, cash, 1_000_000, "2026-10-15").await;
    Boa {
        company_id,
        bank,
        cash,
        expense,
    }
}

fn figures(found: &AccountMonths) -> Vec<(i64, i64, Option<i64>)> {
    found
        .months
        .iter()
        .map(|month| (month.money_in, month.money_out, month.balance))
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_months_show_the_money_and_the_balances_of_ac_30_and_ac_31(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    let (from, until) = (date("2026-06-01"), date("2026-12-01"));

    let found = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    assert_eq!(
        figures(&found),
        [
            (8_000_000, 5_000_000, Some(13_000_000)),
            (6_000_000, 9_000_000, Some(10_000_000)),
            (0, 0, Some(10_000_000)),
            (4_000_000, 15_500_000, Some(-1_500_000)),
            (12_000_000, 4_500_000, Some(6_000_000)),
            (3_000_000, 2_000_000, Some(7_000_000)),
        ]
    );
    assert_eq!(found.months[0].month, from);
    assert_eq!(found.months[5].month, date("2026-11-01"));
    assert!(!found.dated_ahead);

    let expense = entry(
        &pool,
        (boa.company_id, boa.bank),
        "out",
        500_000,
        "2026-10-10",
        boa.expense,
    )
    .await;
    let with_expense = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    assert_eq!(
        figures(&with_expense)[4..],
        [
            (12_000_000, 5_000_000, Some(5_500_000)),
            (3_000_000, 2_000_000, Some(6_500_000)),
        ]
    );
    sqlx::query("UPDATE finance.transactions SET deleted_at = now() WHERE id = $1")
        .bind(expense)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        account_months(&pool, boa.company_id, None, from, until).await,
        Some(found)
    );
}

#[sqlx::test(migrations = false)]
async fn one_account_sees_its_transfers_and_a_month_before_it_has_no_balance(pool: PgPool) {
    let boa = boa_safra(&pool).await;

    let cash = account_months(
        &pool,
        boa.company_id,
        Some(boa.cash),
        date("2026-04-01"),
        date("2026-12-01"),
    )
    .await
    .unwrap();
    assert_eq!(
        figures(&cash),
        [
            (0, 0, None),
            (0, 0, None),
            (0, 0, Some(200_000)),
            (0, 0, Some(200_000)),
            (0, 0, Some(200_000)),
            (0, 0, Some(200_000)),
            (1_000_000, 0, Some(1_200_000)),
            (0, 0, Some(1_200_000)),
        ]
    );
    let bank = account_months(
        &pool,
        boa.company_id,
        Some(boa.bank),
        date("2026-10-01"),
        date("2026-12-01"),
    )
    .await
    .unwrap();
    assert_eq!(
        figures(&bank),
        [
            (12_000_000, 5_500_000, Some(4_800_000)),
            (3_000_000, 2_000_000, Some(5_800_000)),
        ]
    );
    let mut conn = pool.acquire().await.unwrap();
    assert_eq!(
        find_account_balances(&mut conn, boa.company_id)
            .await
            .unwrap(),
        [
            AccountBalance {
                id: boa.bank,
                name: "Banco".to_string(),
                balance: 5_800_000,
            },
            AccountBalance {
                id: boa.cash,
                name: "Caixa".to_string(),
                balance: 1_200_000,
            },
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn an_account_removed_or_of_another_company_has_no_months(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    let (from, until) = (date("2026-06-01"), date("2026-12-01"));
    sqlx::query("UPDATE finance.accounts SET deleted_at = now() WHERE id = $1")
        .bind(boa.cash)
        .execute(&pool)
        .await
        .unwrap();

    for (company_id, account_id) in [(boa.company_id, boa.cash), (Uuid::now_v7(), boa.bank)] {
        assert_eq!(
            account_months(&pool, company_id, Some(account_id), from, until).await,
            None
        );
    }
    let all = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    assert_eq!(all.months[4].balance, Some(6_000_000));
    assert_eq!(all.months[4].money_out, 4_500_000);
}

#[sqlx::test(migrations = false)]
async fn a_transfer_to_an_account_that_left_the_set_is_money_out(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    sqlx::query("UPDATE finance.accounts SET company_id = $2 WHERE id = $1")
        .bind(boa.cash)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();

    let october = account_months(
        &pool,
        boa.company_id,
        None,
        date("2026-10-01"),
        date("2026-11-01"),
    )
    .await
    .unwrap();

    assert_eq!(
        figures(&october),
        [(12_000_000, 5_500_000, Some(4_800_000))]
    );
    assert!(october.dated_ahead);
}

#[sqlx::test(migrations = false)]
async fn a_payment_between_companies_is_money_in_and_out(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    for (direction, amount) in [("in", 30), ("out", 4)] {
        let paid = entry(
            &pool,
            (boa.company_id, boa.bank),
            direction,
            amount,
            "2026-10-20",
            boa.expense,
        )
        .await;
        sqlx::query(
            "UPDATE finance.transactions
             SET origin = 'intercompany', origin_id = $2, category_id = NULL WHERE id = $1",
        )
        .bind(paid)
        .bind(Uuid::now_v7())
        .execute(&pool)
        .await
        .unwrap();
    }

    let october = account_months(
        &pool,
        boa.company_id,
        None,
        date("2026-10-01"),
        date("2026-11-01"),
    )
    .await
    .unwrap();

    assert_eq!(
        figures(&october),
        [(12_000_030, 4_500_004, Some(6_000_026))]
    );
}

#[sqlx::test(migrations = false)]
async fn money_or_an_opening_dated_after_the_window_is_told(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    let (from, until) = (date("2026-06-01"), date("2026-12-01"));
    let before = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    let ahead = entry(
        &pool,
        (boa.company_id, boa.bank),
        "out",
        700,
        "2026-12-01",
        boa.expense,
    )
    .await;

    let found = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    assert!(found.dated_ahead);
    assert_eq!(found.months, before.months);
    let cash = account_months(&pool, boa.company_id, Some(boa.cash), from, until).await;
    assert!(!cash.unwrap().dated_ahead);

    sqlx::query("UPDATE finance.transactions SET deleted_at = now() WHERE id = $1")
        .bind(ahead)
        .execute(&pool)
        .await
        .unwrap();
    account(&pool, boa.company_id, "Nova", 5_000, "2026-12-01").await;
    let found = account_months(&pool, boa.company_id, None, from, until)
        .await
        .unwrap();
    assert!(found.dated_ahead);
    assert_eq!(found.months, before.months);
}

#[sqlx::test(migrations = false)]
async fn the_edges_of_the_month_hold_in_february_and_at_the_turn_of_the_year(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(&pool, company_id, "Banco", 0, "2027-12-31").await;
    let income = new_category(&pool, company_id, "Receita", CategoryKind::Income).await;
    for (day, amount) in [
        ("2027-12-31", 1),
        ("2028-01-01", 20),
        ("2028-02-29", 300),
        ("2028-03-01", 4_000),
    ] {
        entry(&pool, (company_id, bank), "in", amount, day, income).await;
    }

    let found = account_months(
        &pool,
        company_id,
        None,
        date("2027-12-01"),
        date("2028-04-01"),
    )
    .await
    .unwrap();
    assert_eq!(
        figures(&found),
        [
            (1, 0, Some(1)),
            (20, 0, Some(21)),
            (300, 0, Some(321)),
            (4_000, 0, Some(4_321)),
        ]
    );
    let months = categories(
        &pool,
        company_id,
        CategoryKind::Income,
        "2027-12-01",
        "2028-04-01",
    )
    .await;
    let by_month: Vec<i64> = months[0]
        .amounts
        .iter()
        .map(|amount| amount.amount)
        .collect();
    assert_eq!(by_month, [1, 20, 300, 4_000]);
}

async fn balance_of(pool: &PgPool, company_id: Uuid, accounts: &str) -> i64 {
    number(
        pool,
        format!(
            "SELECT COALESCE(SUM(a.opening_balance + COALESCE((
                      SELECT SUM(CASE WHEN t.direction = 'in' THEN t.amount ELSE -t.amount END)
                      FROM finance.transactions t
                      WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0)), 0)::bigint
             FROM finance.accounts a WHERE a.company_id = '{company_id}' AND {accounts}"
        ),
    )
    .await
}

#[sqlx::test(migrations = false)]
async fn the_months_close_and_reach_the_balance_of_the_number_card(pool: PgPool) {
    let kit = prepare(&pool).await;
    let company_id = kit.company_id;
    let (from, until) = window(12);
    let id = |n: i64| format!("public.uid('{company_id}', 'account', {n})");
    run(
        &pool,
        &format!(
            "UPDATE finance.accounts SET opening_on = DATE '{until}' - 100 WHERE id = {};
             DELETE FROM finance.transactions
             WHERE account_id = {} AND occurred_on < DATE '{until}' - 100;
             INSERT INTO finance.accounts
               (id, company_id, name, kind, opening_balance, opening_on, created_at)
             VALUES ({}, '{company_id}', 'Futura', 'cash', 54321, '{until}', now());
             INSERT INTO finance.transactions
               (id, company_id, account_id, direction, amount, occurred_on, description, origin,
                origin_id, created_at)
             SELECT gen_random_uuid(), '{company_id}',
                    public.uid('{company_id}', 'account',
                               CASE d WHEN 'out' THEN 1 + n % 6 ELSE 1 + (n + 1) % 6 END),
                    d, 1000 + n, DATE '{until}' - n, 'Transferência', 'transfer',
                    public.uid('{company_id}', 'transfer', n), now()
             FROM generate_series(1, 90) n, unnest(ARRAY['in', 'out']) d;
             UPDATE finance.transactions SET occurred_on = DATE '{until}' + 3
             WHERE id = public.uid('{company_id}', 'transaction', 5);
             UPDATE finance.transactions SET deleted_at = NULL
             WHERE id = public.uid('{company_id}', 'transaction', 5);",
            id(2),
            id(2),
            id(9),
        ),
    )
    .await;
    let found = account_months(&pool, company_id, None, from, until)
        .await
        .unwrap();
    assert!(found.dated_ahead);
    assert_eq!(found.months.len(), 12);

    let mut previous: Option<AccountMonth> = None;
    for month in &found.months {
        let next = next_month(month.month);
        let openings = number(
            &pool,
            format!(
                "SELECT COALESCE(SUM(opening_balance), 0)::bigint FROM finance.accounts
                 WHERE company_id = '{company_id}' AND opening_on >= '{}' AND opening_on < '{next}'",
                month.month
            ),
        )
        .await;
        if let Some(previous) = previous {
            assert_eq!(
                month.balance.unwrap(),
                previous.balance.unwrap() + month.money_in - month.money_out + openings,
                "{}",
                month.month
            );
        }
        previous = Some(*month);
    }

    let later = number(
        &pool,
        format!(
            "SELECT ((SELECT COALESCE(SUM(CASE WHEN direction = 'in' THEN amount ELSE -amount END), 0)
                      FROM finance.transactions WHERE company_id = '{company_id}'
                        AND deleted_at IS NULL AND occurred_on >= '{until}')
                     + (SELECT SUM(opening_balance) FROM finance.accounts
                        WHERE company_id = '{company_id}' AND opening_on >= '{until}'))::bigint"
        ),
    )
    .await;
    let removed = balance_of(&pool, company_id, "a.deleted_at IS NOT NULL").await;
    assert!(removed != 0 && later != 0);
    let mut conn = pool.acquire().await.unwrap();
    let card = find_account_balance_total(&mut conn, company_id, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.months[11].balance.unwrap() + later - removed, card);

    let listed: Vec<AccountBalance> = ListAccountsUseCase::new(repositories(&pool))
        .handle(
            &kit.owner(),
            ListAccountsRequest {
                kind: None,
                page: Some(1),
                per_page: Some(100),
            },
        )
        .await
        .unwrap()
        .data
        .into_iter()
        .map(|view| AccountBalance {
            id: view.account.id(),
            name: view.account.name().to_string(),
            balance: view.balance,
        })
        .collect();
    let balances = find_account_balances(&mut conn, company_id).await.unwrap();
    assert_eq!(balances, listed);
    assert_eq!(balances.len(), 6);
    assert_eq!(
        balances.iter().map(|account| account.balance).sum::<i64>(),
        card
    );
}

fn overdue(schedule: &OpenSchedule) -> i64 {
    schedule.overdue_to_30_days
        + schedule.overdue_31_to_60_days
        + schedule.overdue_61_to_90_days
        + schedule.overdue_over_90_days
}

fn open(schedule: &OpenSchedule) -> i64 {
    overdue(schedule) + schedule.by_month.values().sum::<i64>() + schedule.later
}

#[sqlx::test(migrations = false)]
async fn the_due_columns_add_up_to_the_number_cards(pool: PgPool) {
    let kit = prepare(&pool).await;
    let today = calendar::today();
    let until = month_of(today).checked_add_months(Months::new(2)).unwrap();
    let mut conn = pool.acquire().await.unwrap();

    let columns = find_open_by_due(&mut conn, kit.company_id, today, until)
        .await
        .unwrap();
    let cards = find_title_totals(&mut conn, kit.company_id, None, today)
        .await
        .unwrap();

    for (schedule, card) in [
        (&columns.receivable, cards.receivable),
        (&columns.payable, cards.payable),
    ] {
        assert_eq!(open(schedule), card.open_amount);
        assert_eq!(overdue(schedule), card.overdue_amount);
        assert!(schedule.later > 0 && !schedule.by_month.is_empty());
        assert!(
            schedule
                .by_month
                .keys()
                .all(|month| *month >= month_of(today) && *month < until)
        );
    }
}

#[sqlx::test(migrations = false)]
async fn each_installment_counts_in_its_own_month_and_delay_ac_32_and_ac_48(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let income = new_category(&pool, company_id, "Receita", CategoryKind::Income).await;
    let expense = new_category(&pool, company_id, "Despesa", CategoryKind::Expense).await;
    title(
        &pool,
        company_id,
        "receivable",
        income,
        &[
            ("2026-11-10", 700_000, 200_000),
            ("2026-09-01", 300_000, 0),
            ("2026-11-30", 1_200_000, 0),
            ("2026-12-15", 3_000_000, 0),
            ("2027-02-28", 1_000_000, 0),
            ("2026-12-20", 900_000, 900_000),
        ],
    )
    .await;
    title(
        &pool,
        company_id,
        "payable",
        expense,
        &[
            ("2026-08-20", 500_000, 0),
            ("2026-11-28", 300_000, 0),
            ("2026-12-01", 2_000_000, 0),
            ("2027-01-31", 1_500_000, 0),
            ("2027-08-10", 4_000_000, 0),
        ],
    )
    .await;
    let gone = title(
        &pool,
        company_id,
        "payable",
        expense,
        &[("2026-11-28", 77, 0)],
    )
    .await;
    sqlx::query("UPDATE finance.titles SET deleted_at = now() WHERE id = $1")
        .bind(gone)
        .execute(&pool)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();

    let found = find_open_by_due(
        &mut conn,
        company_id,
        date("2026-11-26"),
        date("2027-05-01"),
    )
    .await
    .unwrap();

    assert_eq!(
        found,
        OpenByDue {
            receivable: OpenSchedule {
                overdue_to_30_days: 500_000,
                overdue_61_to_90_days: 300_000,
                by_month: BTreeMap::from([
                    (date("2026-11-01"), 1_200_000),
                    (date("2026-12-01"), 3_000_000),
                    (date("2027-02-01"), 1_000_000),
                ]),
                ..OpenSchedule::default()
            },
            payable: OpenSchedule {
                overdue_over_90_days: 500_000,
                by_month: BTreeMap::from([
                    (date("2026-11-01"), 300_000),
                    (date("2026-12-01"), 2_000_000),
                    (date("2027-01-01"), 1_500_000),
                ]),
                later: 4_000_000,
                ..OpenSchedule::default()
            },
        }
    );
}

#[sqlx::test(migrations = false)]
async fn the_delay_bands_and_the_window_start_and_end_on_their_days(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let income = new_category(&pool, company_id, "Receita", CategoryKind::Income).await;
    let today = date("2026-12-24");
    let days = |late: i64| (today - chrono::Duration::days(late)).to_string();
    let dues = [0, 1, 30, 31, 60, 61, 90, 91].map(days);
    let mut installments: Vec<(&str, i64, i64)> = dues
        .iter()
        .zip([1, 10, 100, 1_000, 10_000, 100_000, 1_000_000, 10_000_000])
        .map(|(due_on, amount)| (due_on.as_str(), amount, 0))
        .collect();
    installments.push(("2027-05-31", 5, 0));
    installments.push(("2027-06-01", 7, 0));
    title(&pool, company_id, "receivable", income, &installments).await;
    let mut conn = pool.acquire().await.unwrap();

    let found = find_open_by_due(&mut conn, company_id, today, date("2027-06-01"))
        .await
        .unwrap();

    assert_eq!(
        found.receivable,
        OpenSchedule {
            overdue_to_30_days: 110,
            overdue_31_to_60_days: 11_000,
            overdue_61_to_90_days: 1_100_000,
            overdue_over_90_days: 10_000_000,
            by_month: BTreeMap::from([(date("2026-12-01"), 1), (date("2027-05-01"), 5)]),
            later: 7,
        }
    );
    assert_eq!(found.payable, OpenSchedule::default());
}

#[sqlx::test(migrations = false)]
async fn the_expenses_equal_the_expense_report_of_each_month(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = repositories(&pool);
    mirror(&pool, &pg, &kit).await;
    let bank = account(&pool, kit.company_id, "Conta dos acertos", 0, "2026-01-01").await;
    let own = new_category(&pool, kit.company_id, "Acerto", CategoryKind::Expense).await;
    sqlx::query("UPDATE finance.categories SET system_key = 'intercompany_payable' WHERE id = $1")
        .bind(own)
        .execute(&pool)
        .await
        .unwrap();
    for (amount, origin) in [(7_000, "manual"), (8_000, "employee_payment")] {
        let bill = title(
            &pool,
            kit.company_id,
            "payable",
            own,
            &[("2026-03-10", amount, amount)],
        )
        .await;
        sqlx::query("UPDATE finance.titles SET origin = $2, origin_id = $3 WHERE id = $1")
            .bind(bill)
            .bind(origin)
            .bind((origin != "manual").then(Uuid::now_v7))
            .execute(&pool)
            .await
            .unwrap();
        pay(&pool, kit.company_id, bank, bill, "2026-03-10").await;
    }
    let whole = categories(
        &pool,
        kit.company_id,
        CategoryKind::Expense,
        "2025-04-01",
        "2026-04-01",
    )
    .await;
    assert!(whole.iter().any(|line| line.name == "Arrendamento antigo"));
    let acerto = whole.iter().find(|line| line.id == own).unwrap();
    assert_eq!((paid(acerto, false), paid(acerto, true)), (0, 8_000));

    for (from, to, until) in [
        ("2025-03-01", "2025-03-31", "2025-04-01"),
        ("2026-02-01", "2026-02-28", "2026-03-01"),
        ("2026-03-01", "2026-03-31", "2026-04-01"),
        ("2026-04-01", "2026-04-30", "2026-05-01"),
    ] {
        let found = categories(&pool, kit.company_id, CategoryKind::Expense, from, until).await;
        let report = answer(&pg, &kit, &kit.owner(), from, to).await;
        let expected: HashMap<Uuid, (String, i64)> = report
            .categories
            .iter()
            .filter(|line| line.amounts.paid != 0)
            .map(|line| {
                (
                    line.category_id,
                    (line.category_name.clone(), line.amounts.paid),
                )
            })
            .collect();
        let drawn: HashMap<Uuid, (String, i64)> = found
            .iter()
            .filter(|line| !line.outside && paid(line, false) != 0)
            .map(|line| (line.id, (line.name.clone(), paid(line, false))))
            .collect();
        assert_eq!(drawn, expected, "{from}");
        assert_eq!(
            found.iter().map(|line| paid(line, true)).sum::<i64>(),
            report.personnel.unwrap().paid,
            "{from}"
        );
        let outside = report.outside;
        assert_eq!(
            found
                .iter()
                .filter(|line| line.outside)
                .map(|line| paid(line, false))
                .sum::<i64>(),
            outside.grain_purchase.map_or(0, |line| line.paid)
                + outside.withheld_taxes.map_or(0, |line| line.paid),
            "{from}"
        );
        for line in &found {
            let hidden =
                ["Arrendamento antigo", "Salários antigos", "Acerto"].contains(&&*line.name);
            let alone = category(&pool, kit.company_id, line.id, from, until).await;
            assert_eq!(alone, (!hidden).then(|| line.clone()), "{}", line.name);
        }
        let total: i64 = whole
            .iter()
            .flat_map(|line| &line.amounts)
            .filter(|amount| amount.month == date(from))
            .map(|amount| amount.amount)
            .sum();
        if from.starts_with("2026-0") && from < "2026-04" {
            assert_eq!(
                total,
                found
                    .iter()
                    .flat_map(|line| &line.amounts)
                    .map(|amount| amount.amount)
                    .sum::<i64>()
            );
        }
    }
}

#[sqlx::test(migrations = false)]
async fn the_income_equals_the_category_report(pool: PgPool) {
    let boa = boa_safra(&pool).await;
    let company_id = boa.company_id;
    let sales = new_category(&pool, company_id, "Vendas", CategoryKind::Income).await;
    let own = new_category(&pool, company_id, "Acerto", CategoryKind::Income).await;
    sqlx::query(
        "UPDATE finance.categories SET system_key = 'intercompany_receivable' WHERE id = $1",
    )
    .bind(own)
    .execute(&pool)
    .await
    .unwrap();
    for (category_id, amount) in [(sales, 90_000), (own, 40_000)] {
        let sold = title(
            &pool,
            company_id,
            "receivable",
            category_id,
            &[("2026-10-10", amount, amount)],
        )
        .await;
        run(
            &pool,
            &format!(
                "INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, account_id, amount, interest,
                    discount, settled_on, created_at)
                 VALUES (gen_random_uuid(), '{company_id}', '{sold}', 1, '{}', {amount}, 700, 50,
                         '2026-10-31', now());",
                boa.bank
            ),
        )
        .await;
    }
    let idle = new_category(&pool, company_id, "Sem uso", CategoryKind::Income).await;

    let found = categories(
        &pool,
        company_id,
        CategoryKind::Income,
        "2026-10-01",
        "2026-11-01",
    )
    .await;
    let owner = crate::application::usecases::fixtures::owner(company_id);
    let report: HashMap<Uuid, i64> = CategoryReportUseCase::new(repositories(&pool))
        .handle(
            &owner,
            CategoryReportRequest {
                from: date("2026-10-01"),
                to: date("2026-10-31"),
            },
        )
        .await
        .unwrap()
        .data
        .into_iter()
        .filter(|line| line.category.kind() == CategoryKind::Income && line.done != 0)
        .map(|line| (line.category.id(), line.done))
        .collect();
    let drawn: HashMap<Uuid, i64> = found
        .iter()
        .map(|line| (line.id, paid(line, false)))
        .collect();
    assert_eq!(drawn, report);
    assert_eq!(drawn[&sales], 90_650);
    assert!(!drawn.contains_key(&own));

    let of = |id| category(&pool, company_id, id, "2026-10-01", "2026-11-01");
    assert_eq!(
        of(sales).await.as_ref(),
        found.iter().find(|line| line.id == sales)
    );
    assert_eq!(of(own).await, None);
    assert_eq!(of(Uuid::now_v7()).await, None);
    let idle = of(idle).await.unwrap();
    assert_eq!((idle.name.as_str(), idle.amounts.len()), ("Sem uso", 0));
    assert_eq!(
        category(&pool, Uuid::now_v7(), sales, "2026-10-01", "2026-11-01").await,
        None
    );
}

#[sqlx::test(migrations = false)]
async fn interest_and_discounts_are_a_figure_and_stay_in_the_category_of_the_bill(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(&pool, company_id, "Banco", 0, "2026-01-01").await;
    let energy = new_category(&pool, company_id, "Energia", CategoryKind::Expense).await;
    let sales = new_category(&pool, company_id, "Vendas", CategoryKind::Income).await;
    let own = (company_id, bank);
    let bill = async |kind: &str, category_id: Uuid| {
        let installments = [("2026-03-10", 80_000, 80_000)];
        title(&pool, company_id, kind, category_id, &installments).await
    };
    let power = bill("payable", energy).await;
    pay_with(&pool, own, power, (80_000, 1_600, 0), "2026-03-31").await;
    let early = bill("payable", energy).await;
    pay_with(&pool, own, early, (80_000, 0, 700), "2026-04-01").await;
    let undone = bill("payable", energy).await;
    let payment = pay_with(&pool, own, undone, (80_000, 5_000, 0), "2026-03-15").await;
    let removed = bill("payable", energy).await;
    pay_with(&pool, own, removed, (80_000, 6_000, 0), "2026-03-15").await;
    let sale = bill("receivable", sales).await;
    pay_with(&pool, own, sale, (40_000, 250, 0), "2026-03-01").await;
    pay_with(&pool, own, sale, (40_000, 0, 90), "2026-03-20").await;
    run(
        &pool,
        &format!(
            "UPDATE finance.settlements SET deleted_at = now() WHERE id = '{payment}';
             UPDATE finance.titles SET deleted_at = now() WHERE id = '{removed}';"
        ),
    )
    .await;

    let totals = async |company_id: Uuid, from: &str, until: &str| {
        let mut conn = pool.acquire().await.unwrap();
        find_interest_and_discounts(&mut conn, company_id, date(from), date(until), false)
            .await
            .unwrap()
    };
    let march = totals(company_id, "2026-03-01", "2026-04-01").await;
    let april = totals(company_id, "2026-04-01", "2026-05-01").await;
    let another = totals(Uuid::now_v7(), "2026-03-01", "2026-05-01").await;
    let in_report = category(&pool, company_id, energy, "2026-03-01", "2026-04-01").await;

    assert_eq!(
        march,
        InterestAndDiscountTotals {
            interest_paid: 1_600,
            interest_received: 250,
            discount_obtained: 0,
            discount_given: 90,
        }
    );
    assert_eq!(
        april,
        InterestAndDiscountTotals {
            discount_obtained: 700,
            ..Default::default()
        }
    );
    assert_eq!(another, InterestAndDiscountTotals::default());
    assert_eq!(paid(&in_report.unwrap(), false), 81_600);
}

#[sqlx::test(migrations = false)]
async fn the_interest_of_payroll_is_only_for_who_reads_payroll(pool: PgPool) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(&pool, company_id, "Banco", 0, "2026-01-01").await;
    let energy = new_category(&pool, company_id, "Energia", CategoryKind::Expense).await;
    let payroll = new_category(&pool, company_id, "Folha", CategoryKind::Expense).await;
    let mark = format!("UPDATE finance.categories SET is_payroll = true WHERE id = '{payroll}'");
    run(&pool, &mark).await;
    let installments = [("2026-03-10", 80_000, 80_000)];
    for (category_id, interest, discount) in [(energy, 1_600, 30), (payroll, 9_000, 400)] {
        let bill = title(&pool, company_id, "payable", category_id, &installments).await;
        let amounts = (80_000, interest, discount);
        pay_with(&pool, (company_id, bank), bill, amounts, "2026-03-10").await;
    }
    let salary = title(&pool, company_id, "payable", energy, &installments).await;
    let own = (company_id, bank);
    pay_with(&pool, own, salary, (80_000, 70, 5), "2026-03-10").await;
    run(
        &pool,
        &format!(
            "UPDATE finance.titles SET origin = 'employee_payment', origin_id = gen_random_uuid()
             WHERE id = '{salary}'"
        ),
    )
    .await;

    let paid = async |with_payroll: bool| {
        let mut conn = pool.acquire().await.unwrap();
        let (from, until) = (date("2026-03-01"), date("2026-04-01"));
        let found = find_interest_and_discounts(&mut conn, company_id, from, until, with_payroll)
            .await
            .unwrap();
        (found.interest_paid, found.discount_obtained)
    };

    assert_eq!(paid(false).await, (1_600, 30));
    assert_eq!(paid(true).await, (10_670, 435));
}

#[sqlx::test(migrations = false)]
async fn a_compensation_counts_and_what_was_not_charged_does_not(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = repositories(&pool);
    mirror(&pool, &pg, &kit).await;
    let company_id = kit.company_id;
    let repairs = new_category(&pool, company_id, "Reparos", CategoryKind::Expense).await;
    let services = new_category(&pool, company_id, "Serviços", CategoryKind::Income).await;
    let amount = 111_111;
    let mut titles = Vec::new();
    for (kind, category_id) in [("payable", repairs), ("receivable", services)] {
        titles.push(
            title(
                &pool,
                company_id,
                kind,
                category_id,
                &[("2026-03-10", amount, amount)],
            )
            .await,
        );
    }
    free_offsets(&pool).await;
    for bill in &titles {
        for (purpose, amount) in [
            ("barter", 1),
            ("not_charged", 10),
            ("creditor_forgave", 100),
            ("intercompany_not_charged", 1_000),
        ] {
            compensate(&pool, company_id, *bill, purpose, amount).await;
        }
    }

    let report = CategoryReportUseCase::new(pg)
        .handle(
            &kit.owner(),
            CategoryReportRequest {
                from: date("2026-03-01"),
                to: date("2026-03-31"),
            },
        )
        .await
        .unwrap()
        .data;
    for category_id in [repairs, services] {
        let found = category(&pool, company_id, category_id, "2026-03-01", "2026-04-01")
            .await
            .unwrap();
        assert_eq!(paid(&found, false), 1);
        let line = report
            .iter()
            .find(|line| line.category.id() == category_id)
            .unwrap();
        assert_eq!(line.done, 1);
    }
}

#[sqlx::test(migrations = false)]
async fn another_company_never_enters_the_charts(pool: PgPool) {
    let kit = prepare(&pool).await;
    let today = calendar::today();
    let (from, until) = window(12);
    let read = async |company_id: Uuid| {
        let mut conn = pool.acquire().await.unwrap();
        (
            find_account_months(&mut conn, company_id, None, from, until)
                .await
                .unwrap(),
            find_account_balances(&mut conn, company_id).await.unwrap(),
            find_open_by_due(&mut conn, company_id, today, until)
                .await
                .unwrap(),
            find_categories_by_month(&mut conn, company_id, CategoryKind::Expense, from, until)
                .await
                .unwrap(),
            sorted(
                &find_paid_by_partner(&mut conn, company_id, from, until)
                    .await
                    .unwrap(),
            ),
            sorted(
                &find_open_by_partner(&mut conn, company_id, TitleKind::Receivable)
                    .await
                    .unwrap(),
            ),
            find_payable_by_category(&mut conn, company_id)
                .await
                .unwrap(),
            find_trades_by_month(&mut conn, company_id, kit.soybean.id, None, from, until)
                .await
                .unwrap(),
            find_board_prices_by_month(
                &mut conn,
                company_id,
                kit.soybean.id,
                &[Utc::now()],
                Utc::now(),
            )
            .await
            .unwrap(),
        )
    };
    let before = read(kit.company_id).await;
    let other = Uuid::now_v7();
    seed(&pool, other, &kit, 120).await;

    assert_eq!(read(kit.company_id).await, before);
    let others = read(other).await;
    assert_ne!(others.0, before.0);
    assert_ne!(others.2, before.2);
    assert_ne!(others.3, before.3);
    assert_ne!(others.5, before.5);
    assert_ne!(others.6, before.6);
    assert_ne!(others.7, before.7);
    let nobody = read(Uuid::now_v7()).await;
    assert!(nobody.0.unwrap().months.iter().all(|month| (
        month.money_in,
        month.money_out,
        month.balance
    ) == (0, 0, None)));
    assert_eq!(nobody.1, []);
    assert_eq!(nobody.2, OpenByDue::default());
    assert_eq!(nobody.3, []);
    assert_eq!((nobody.4, nobody.5), (Vec::new(), Vec::new()));
    assert_eq!(nobody.6, []);
    assert_eq!((nobody.7, nobody.8), (BTreeMap::new(), vec![None]));
}

#[sqlx::test(migrations = false)]
async fn the_charts_run_in_a_read_only_transaction_and_keep_its_timeout(pool: PgPool) {
    let kit = prepare(&pool).await;
    let (from, until) = window(12);
    let mut transaction = pool
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await
        .unwrap();
    let conn = &mut *transaction;
    sqlx::query("SET LOCAL statement_timeout = 4321")
        .execute(&mut *conn)
        .await
        .unwrap();

    find_account_months(conn, kit.company_id, None, from, until)
        .await
        .unwrap()
        .unwrap();
    find_account_balances(conn, kit.company_id).await.unwrap();
    find_open_by_due(conn, kit.company_id, calendar::today(), until)
        .await
        .unwrap();
    find_categories_by_month(conn, kit.company_id, CategoryKind::Expense, from, until)
        .await
        .unwrap();

    find_paid_by_partner(conn, kit.company_id, from, until)
        .await
        .unwrap();
    find_open_by_partner(conn, kit.company_id, TitleKind::Payable)
        .await
        .unwrap();
    find_payable_by_category(conn, kit.company_id)
        .await
        .unwrap();
    find_trades_by_month(conn, kit.company_id, kit.corn.id, None, from, until)
        .await
        .unwrap();
    find_board_prices_by_month(conn, kit.company_id, kit.corn.id, &[], Utc::now())
        .await
        .unwrap();

    let timeout: String = sqlx::query_scalar("SELECT current_setting('statement_timeout')")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(timeout, "4321ms");
    let kept: Vec<String> = sqlx::query_scalar("SELECT statement FROM pg_prepared_statements")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert!(kept.iter().all(|statement| {
        !["moved", "sums", "traded_on"]
            .iter()
            .any(|custom| statement.contains(custom))
    }));
}

fn sorted(partners: &[PartnerAmount]) -> Vec<(Option<Uuid>, i64)> {
    let mut found: Vec<(Option<Uuid>, i64)> = partners
        .iter()
        .map(|partner| (partner.partner_id, partner.amount))
        .collect();
    found.sort_unstable();
    found
}

#[sqlx::test(migrations = false)]
async fn what_the_suppliers_received_equals_the_expense_report(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = repositories(&pool);
    mirror(&pool, &pg, &kit).await;
    let company_id = kit.company_id;
    let bank = account(&pool, company_id, "Conta dos acertos", 0, "2026-01-01").await;
    let own = new_category(&pool, company_id, "Acerto", CategoryKind::Expense).await;
    sqlx::query("UPDATE finance.categories SET system_key = 'intercompany_payable' WHERE id = $1")
        .bind(own)
        .execute(&pool)
        .await
        .unwrap();
    let bill = title(
        &pool,
        company_id,
        "payable",
        own,
        &[("2026-03-10", 7_000, 7_000)],
    )
    .await;
    pay(&pool, company_id, bank, bill, "2026-03-10").await;
    let mut conn = pool.acquire().await.unwrap();

    let mut suppliers_seen = 0;
    for (from, to, until) in [
        ("2025-03-01", "2025-03-31", "2025-04-01"),
        ("2026-02-01", "2026-02-28", "2026-03-01"),
        ("2026-03-01", "2026-03-31", "2026-04-01"),
        ("2026-04-01", "2026-04-30", "2026-05-01"),
    ] {
        let found = find_paid_by_partner(&mut conn, company_id, date(from), date(until))
            .await
            .unwrap();
        let report = answer(&pg, &kit, &kit.owner(), from, to).await;
        let suppliers = report.suppliers.unwrap();
        assert!(suppliers.others.is_none_or(|others| others.paid == 0));
        let mut expected: Vec<(Option<Uuid>, i64)> = suppliers
            .top
            .iter()
            .map(|supplier| (Some(supplier.payee_id), supplier.paid))
            .chain(suppliers.none.map(|none| (None, none.paid)))
            .filter(|(_, paid)| *paid != 0)
            .collect();
        expected.sort_unstable();
        suppliers_seen += expected.len();
        let mut drawn = sorted(&found);
        drawn.retain(|(_, paid)| *paid != 0);
        assert_eq!(drawn, expected, "{from}");
        assert_eq!(
            drawn.iter().map(|(_, paid)| paid).sum::<i64>(),
            report.total.paid - report.personnel.map_or(0, |personnel| personnel.paid),
            "{from}"
        );
    }
    assert!(suppliers_seen > 3);
}

#[sqlx::test(migrations = false)]
async fn what_is_open_by_name_adds_up_to_the_number_cards_without_the_payroll(pool: PgPool) {
    let kit = prepare(&pool).await;
    let company_id = kit.company_id;
    let wages = new_category(&pool, company_id, "Salários", CategoryKind::Expense).await;
    let own = new_category(&pool, company_id, "Acerto", CategoryKind::Expense).await;
    let repairs = new_category(&pool, company_id, "Reparos", CategoryKind::Expense).await;
    run(
        &pool,
        &format!(
            "UPDATE finance.categories SET is_payroll = true WHERE id = '{wages}';
             UPDATE finance.categories SET system_key = 'intercompany_payable' WHERE id = '{own}'"
        ),
    )
    .await;
    let due = |amount| [("2026-03-10", amount, 0)];
    title(&pool, company_id, "payable", wages, &due(700_001)).await;
    title(&pool, company_id, "payable", own, &due(50_000)).await;
    let pay_slip = title(&pool, company_id, "payable", repairs, &due(800_002)).await;
    let nobody = title(&pool, company_id, "payable", repairs, &due(9_000)).await;
    run(
        &pool,
        &format!(
            "UPDATE finance.titles SET origin = 'employee_payment', origin_id = gen_random_uuid()
             WHERE id = '{pay_slip}';
             UPDATE finance.titles SET partner_id = NULL WHERE id = '{nobody}'"
        ),
    )
    .await;
    let mut conn = pool.acquire().await.unwrap();

    let cards = find_title_totals(&mut conn, company_id, None, calendar::today())
        .await
        .unwrap();
    let to_receive = find_open_by_partner(&mut conn, company_id, TitleKind::Receivable)
        .await
        .unwrap();
    let to_pay = find_open_by_partner(&mut conn, company_id, TitleKind::Payable)
        .await
        .unwrap();
    let categories = find_payable_by_category(&mut conn, company_id)
        .await
        .unwrap();

    let total =
        |partners: &[PartnerAmount]| -> i64 { partners.iter().map(|partner| partner.amount).sum() };
    assert_eq!(total(&to_receive), cards.receivable.open_amount);
    assert_eq!(total(&to_pay) + 1_500_003, cards.payable.open_amount);
    assert_eq!(
        categories
            .iter()
            .map(|category| category.amount)
            .sum::<i64>(),
        total(&to_pay)
    );
    assert!(sorted(&to_pay).contains(&(None, 9_000)));
    let of = |id: Uuid| categories.iter().find(|category| category.id == id);
    assert_eq!(of(wages), None);
    assert_eq!(of(repairs).unwrap().amount, 9_000);
    assert_eq!(of(own).unwrap().amount, 50_000);
}

fn added(one: &mut TradedTotals, other: TradedTotals) {
    one.quantity += other.quantity;
    one.priced_quantity += other.priced_quantity;
    one.priced_value += other.priced_value;
}

#[sqlx::test(migrations = false)]
async fn the_trades_of_every_month_add_up_to_the_harvest_position(pool: PgPool) {
    let kit = prepare(&pool).await;
    let (from, until) = window(36);
    let harvests = [kit.harvest.id, kit.old_harvest.id];
    let mut conn = pool.acquire().await.unwrap();
    let position = find_harvest_trade_totals(&mut conn, kit.company_id, &harvests)
        .await
        .unwrap();

    for harvest_id in harvests {
        for product_id in [kit.soybean.id, kit.corn.id] {
            let harvest = Some(harvest_id);
            let months =
                find_trades_by_month(&mut conn, kit.company_id, product_id, harvest, from, until)
                    .await
                    .unwrap();
            let mut total = HarvestTradeTotals::default();
            for month in months.values() {
                added(&mut total.bought, month.bought);
                added(&mut total.sold, month.sold);
            }
            assert!(months.len() > 12);
            assert_eq!(total, position[&harvest_id][&product_id]);
        }
    }
}

#[sqlx::test(migrations = false)]
async fn each_month_has_the_trades_of_its_days_in_every_harvest_and_in_none(pool: PgPool) {
    let kit = prepare(&pool).await;
    let (from, until) = window(12);
    let mut conn = pool.acquire().await.unwrap();
    let months = find_trades_by_month(&mut conn, kit.company_id, kit.soybean.id, None, from, until)
        .await
        .unwrap();

    let mut month = from;
    while month < until {
        let end = next_month(month);
        let trades = months.get(&month).cloned().unwrap_or_default();
        for (traded, table, items, id, day, line) in [
            (
                trades.bought,
                "purchases",
                "purchase_items",
                "purchase_id",
                "purchased_on",
                " AND i.line = 1",
            ),
            (trades.sold, "sales", "sale_items", "sale_id", "sold_on", ""),
        ] {
            let count = async |sum: &str| {
                number(
                    &pool,
                    format!(
                        "SELECT COALESCE(SUM({sum}), 0)::bigint FROM finance.{table} t
                         JOIN finance.{items} i ON i.{id} = t.id{line}
                         WHERE t.company_id = '{}' AND t.product_id = '{}'
                           AND t.{day} BETWEEN '{month}' AND '{}'
                           AND t.status IN ('pending', 'priced')",
                        kit.company_id,
                        kit.soybean.id,
                        end - Days::new(1)
                    ),
                )
                .await
            };
            assert_eq!(traded.quantity, i128::from(count("i.quantity").await));
            assert_eq!(traded.priced_value, i128::from(count("i.value").await));
        }
        month = end;
    }
}

#[sqlx::test(migrations = false)]
async fn the_lousa_of_each_month_is_the_one_in_effect_at_its_end(pool: PgPool) {
    let kit = prepare(&pool).await;
    let now = Utc::now();
    let ends: Vec<DateTime<Utc>> = (0..8)
        .map(|back| now + Duration::days(5) - Duration::days(6 * back))
        .rev()
        .collect();
    let mut conn = pool.acquire().await.unwrap();

    let prices = find_board_prices_by_month(&mut conn, kit.company_id, kit.soybean.id, &ends, now)
        .await
        .unwrap();

    assert_eq!(prices.len(), ends.len());
    assert_eq!(prices[0], None);
    for (price, end) in prices.iter().zip(&ends) {
        let at = now.min(*end - Duration::microseconds(1));
        let listed = find_board_prices_in_effect(&mut *conn, kit.company_id, &[kit.soybean.id], at)
            .await
            .unwrap();
        let listed = listed
            .get(&kit.soybean.id)
            .map(|board| board.price_per_sack);
        assert_eq!(*price, listed, "{end}");
    }
    let edge = number(
        &pool,
        format!(
            "SELECT extract(epoch FROM max(effective_at) - now())::bigint
             FROM finance.board_prices WHERE company_id = '{}'",
            kit.company_id
        ),
    )
    .await;
    assert!(edge > 0);
}

#[sqlx::test(migrations = false)]
async fn the_grain_by_producer_and_by_buyer_equals_the_lists_of_the_period(pool: PgPool) {
    let kit = prepare(&pool).await;
    let other = Uuid::now_v7();
    seed(&pool, other, &kit, 120).await;
    run(
        &pool,
        "UPDATE finance.sales SET buyer_id = NULL WHERE get_byte(uuid_send(id), 0) < 60",
    )
    .await;
    let (from, until) = window(12);
    let (first, last) = (Some(from), Some(until - Days::new(1)));
    let product_id = kit.soybean.id;
    let mut bought: BTreeMap<Option<Uuid>, i64> = BTreeMap::new();
    let mut sold = bought.clone();
    for status in ["pending", "priced"] {
        let mut page = 1;
        loop {
            let purchases = ListPurchasesUseCase::new(repositories(&pool), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ListPurchasesRequest {
                        page: Some(page),
                        per_page: Some(100),
                        producer_id: None,
                        product_id: Some(product_id),
                        harvest_id: None,
                        status: Some(status.to_string()),
                        from: first,
                        to: last,
                        contract_id: None,
                    },
                )
                .await
                .unwrap()
                .data;
            let sales = ListSalesUseCase::new(repositories(&pool), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ListSalesRequest {
                        page: Some(page),
                        per_page: Some(100),
                        buyer_id: None,
                        product_id: Some(product_id),
                        harvest_id: None,
                        status: Some(status.to_string()),
                        from: first,
                        to: last,
                        contract_id: None,
                        ticket_id: None,
                        movement_id: None,
                        unallocated: None,
                        movement_kind: None,
                        awaiting_contract: None,
                    },
                )
                .await
                .unwrap()
                .data;
            if purchases.is_empty() && sales.is_empty() {
                break;
            }
            for purchase in purchases {
                *bought.entry(Some(purchase.producer_id())).or_default() += purchase.quantity();
            }
            for sale in sales {
                *sold.entry(sale.buyer_id()).or_default() += sale.quantity();
            }
            page += 1;
        }
    }
    let mut conn = pool.acquire().await.unwrap();

    let producers = find_bought_by_producer(&mut conn, kit.company_id, product_id, from, until)
        .await
        .unwrap();
    let buyers = find_sold_by_buyer(&mut conn, kit.company_id, product_id, from, until)
        .await
        .unwrap();

    assert!(bought.len() > 5 && sold.len() > 5 && sold.contains_key(&None));
    assert_eq!(sorted(&producers), sorted(&listed(&bought)));
    assert_eq!(sorted(&buyers), sorted(&listed(&sold)));
    let months = find_trades_by_month(&mut conn, kit.company_id, product_id, None, from, until)
        .await
        .unwrap();
    let total = |partners: &[PartnerAmount]| -> i128 {
        partners
            .iter()
            .map(|partner| i128::from(partner.amount))
            .sum()
    };
    assert_eq!(
        total(&producers),
        months.values().map(|month| month.bought.quantity).sum()
    );
    assert_eq!(
        total(&buyers),
        months.values().map(|month| month.sold.quantity).sum()
    );
}

fn listed(partners: &BTreeMap<Option<Uuid>, i64>) -> Vec<PartnerAmount> {
    partners
        .iter()
        .map(|(partner_id, amount)| PartnerAmount {
            partner_id: *partner_id,
            amount: *amount,
            encontro: 0,
        })
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_input_purchases_of_each_month_equal_the_list(pool: PgPool) {
    let kit = prepare(&pool).await;
    let (from, until) = window(6);
    for (company_id, category) in [
        (kit.company_id, "Insumos"),
        (Uuid::now_v7(), "Insumos de outra"),
    ] {
        let category = new_category(&pool, company_id, category, CategoryKind::Expense).await;
        run(
            &pool,
            &format!(
                "INSERT INTO finance.input_purchases
                   (id, company_id, supplier_id, purchased_on, category_id, status, created_at,
                    freight_value)
                 SELECT uid('{company_id}', 'input', n), '{company_id}', gen_random_uuid(),
                        '{until}'::date - n * 3, '{category}',
                        (ARRAY['registered', 'registered', 'canceled', 'reverted'])[1 + n % 4], now(),
                        CASE WHEN n % 3 = 0 THEN 777 END
                 FROM generate_series(1, 90) n;
                 INSERT INTO finance.input_purchase_items
                   (input_purchase_id, line, product_id, quantity, cost)
                 SELECT uid('{company_id}', 'input', n), i, gen_random_uuid(), 10, n * 1000 + i
                 FROM generate_series(1, 90) n CROSS JOIN generate_series(1, 2) i;"
            ),
        )
        .await;
    }
    let mut conn = pool.acquire().await.unwrap();

    let months = find_input_purchases_by_month(&mut conn, kit.company_id, from, until)
        .await
        .unwrap();

    assert_eq!(months.len(), 6);
    assert_eq!(months[0].0, from);
    for (month, amount) in months {
        let listed = ListInputPurchasesUseCase::new(repositories(&pool), kit.ports.clone())
            .handle(
                &kit.owner(),
                ListInputPurchasesRequest {
                    page: None,
                    per_page: Some(100),
                    supplier_id: None,
                    product_id: None,
                    status: Some("registered".to_string()),
                    from: Some(month),
                    to: Some(next_month(month) - Days::new(1)),
                    in_barter: None,
                    pending_delivery: None,
                },
            )
            .await
            .unwrap()
            .data;
        assert!(!listed.is_empty());
        assert_eq!(
            amount,
            listed.iter().map(|purchase| purchase.total()).sum::<i64>()
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_totals_of_the_plantings_equal_their_listed_expenses(pool: PgPool) {
    let kit = prepare(&pool).await;
    let other = Uuid::now_v7();
    seed(&pool, other, &kit, 120).await;
    let plantings: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
    let [one, two, unused] = plantings[..] else {
        unreachable!("three plantings");
    };
    for table in ["titles", "transactions"] {
        run(
            &pool,
            &format!(
                "UPDATE finance.{table}
                 SET planting_id = CASE get_byte(uuid_send(id), 15) % 3
                                     WHEN 0 THEN '{one}'::uuid WHEN 1 THEN '{two}'::uuid END"
            ),
        )
        .await;
    }
    run(
        &pool,
        &format!(
            "UPDATE finance.titles SET origin = 'employee_payment', origin_id = gen_random_uuid()
             WHERE planting_id = '{one}' AND kind = 'payable'"
        ),
    )
    .await;
    let wages = new_category(&pool, kit.company_id, "Salários", CategoryKind::Expense).await;
    run(
        &pool,
        &format!(
            "UPDATE finance.categories SET is_payroll = true WHERE id = '{wages}';
             UPDATE finance.transactions SET category_id = '{wages}'
             WHERE planting_id = '{two}' AND origin = 'manual' AND company_id = '{}'",
            kit.company_id
        ),
    )
    .await;
    let mut conn = pool.acquire().await.unwrap();

    let found = find_totals_of_plantings(&mut conn, kit.company_id, &plantings, true)
        .await
        .unwrap();
    let elsewhere = find_totals_of_plantings(&mut conn, Uuid::now_v7(), &plantings, true)
        .await
        .unwrap();
    let without_payroll = find_totals_of_plantings(&mut conn, kit.company_id, &plantings, false)
        .await
        .unwrap();

    let mut listed: BTreeMap<Uuid, i64> = BTreeMap::new();
    let mut readable: BTreeMap<Uuid, i64> = BTreeMap::new();
    for expense in find_planting_expenses(&pool, kit.company_id, &plantings)
        .await
        .unwrap()
    {
        if expense.planting_id == two && expense.kind == "transaction" {
            assert!(expense.payroll);
        }
        *listed.entry(expense.planting_id).or_default() += expense.amount;
        if !expense.payroll {
            *readable.entry(expense.planting_id).or_default() += expense.amount;
        }
    }
    assert_ne!(listed, readable);
    assert_eq!(
        without_payroll.into_iter().collect::<BTreeMap<_, _>>(),
        readable
    );
    assert_eq!(listed.len(), 2);
    assert!(!listed.contains_key(&unused));
    assert_eq!(found.into_iter().collect::<BTreeMap<_, _>>(), listed);
    assert!(elsewhere.is_empty());
}

/// User, 2026-12-30: a field's bill costs its total less the discounts and what was never charged,
/// with the interest apart. How it was paid changes nothing.
#[sqlx::test(migrations = false)]
async fn a_fields_bill_costs_its_total_less_discounts_and_what_was_never_charged(pool: PgPool) {
    migrate(&pool).await;
    free_offsets(&pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(&pool, company_id, "Banco", 0, "2026-01-01").await;
    let services = new_category(&pool, company_id, "Serviços", CategoryKind::Expense).await;
    let own = (company_id, bank);
    let bill = async || {
        let installments = [("2026-03-10", 600_000, 0), ("2026-04-10", 400_000, 0)];
        let id = title(&pool, company_id, "payable", services, &installments).await;
        run(
            &pool,
            &format!("UPDATE finance.titles SET planting_id = id WHERE id = '{id}'"),
        )
        .await;
        id
    };
    let settle = async |bill: Uuid, amounts: (i64, i64, i64)| {
        pay_with(&pool, own, bill, amounts, "2026-03-10").await
    };
    let undo = async |settlement: Uuid| {
        run(
            &pool,
            &format!("UPDATE finance.settlements SET deleted_at = now() WHERE id = '{settlement}'"),
        )
        .await;
    };
    let mut expected = vec![("open", bill().await, 1_000_000, 0)];

    let discounted = bill().await;
    settle(discounted, (600_000, 0, 50_000)).await;
    expected.push(("discount", discounted, 950_000, 0));

    let late = bill().await;
    settle(late, (600_000, 12_000, 0)).await;
    expected.push(("interest", late, 1_000_000, 12_000));

    let twice = bill().await;
    settle(twice, (600_000, 1_000, 30_000)).await;
    let second = settle(twice, (400_000, 2_000, 20_000)).await;
    run(
        &pool,
        &format!("UPDATE finance.settlements SET installment_number = 2 WHERE id = '{second}'"),
    )
    .await;
    expected.push(("two installments, two payments", twice, 950_000, 3_000));

    let reopened = bill().await;
    undo(settle(reopened, (600_000, 5_000, 40_000)).await).await;
    expected.push(("payment reversed", reopened, 1_000_000, 0));

    let foreign = bill().await;
    let elsewhere = (Uuid::now_v7(), bank);
    pay_with(
        &pool,
        elsewhere,
        foreign,
        (600_000, 5_000, 40_000),
        "2026-03-10",
    )
    .await;
    expected.push(("payment of another company", foreign, 1_000_000, 0));

    for (purpose, amount, cost) in [
        ("creditor_forgave", 300_000, 700_000),
        ("creditor_forgave", 1_000_000, 0),
        ("not_charged", 1_000_000, 0),
        ("intercompany_not_charged", 1_000_000, 0),
        ("encontro", 1_000_000, 1_000_000),
        ("barter", 1_000_000, 1_000_000),
        ("paid_by_other", 1_000_000, 1_000_000),
        ("intercompany_refund", 1_000_000, 1_000_000),
        ("credit_use", 1_000_000, 1_000_000),
        ("contract_advance", 1_000_000, 1_000_000),
    ] {
        let settled = bill().await;
        compensate(&pool, company_id, settled, purpose, amount).await;
        expected.push((purpose, settled, cost, 0));
    }

    let mixed = bill().await;
    settle(mixed, (600_000, 7_000, 25_000)).await;
    compensate(&pool, company_id, mixed, "creditor_forgave", 100_000).await;
    compensate(&pool, company_id, mixed, "encontro", 300_000).await;
    expected.push(("discount, forgiven and encontro", mixed, 875_000, 7_000));

    let retired = bill().await;
    undo(settle(retired, (600_000, 5_000, 40_000)).await).await;
    compensate(&pool, company_id, retired, "reversal", 1_000_000).await;
    expected.push(("reversed after a payment undone", retired, 0, 0));

    let plantings: Vec<Uuid> = expected.iter().map(|(_, planting, ..)| *planting).collect();
    let listed = find_planting_expenses(&pool, company_id, &plantings)
        .await
        .unwrap();
    let mut conn = pool.acquire().await.unwrap();
    let totals: HashMap<Uuid, i64> =
        find_totals_of_plantings(&mut conn, company_id, &plantings, true)
            .await
            .unwrap()
            .into_iter()
            .collect();

    assert_eq!(listed.len(), expected.len());
    for (case, planting, cost, interest) in expected {
        let found = listed
            .iter()
            .find(|expense| expense.planting_id == planting)
            .unwrap();
        assert_eq!((found.amount, found.interest), (cost, interest), "{case}");
        assert_eq!(totals[&planting], cost, "{case}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_general_expenses_are_the_periods_own_without_a_plantio_payroll_or_inputs(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company_id = Uuid::now_v7();
    let bank = account(&pool, company_id, "Banco", 0, "2025-01-01").await;
    let cash = account(&pool, company_id, "Caixa", 0, "2025-01-01").await;
    let energy = new_category(&pool, company_id, "Energia", CategoryKind::Expense).await;
    let wages = new_category(&pool, company_id, "Salários", CategoryKind::Expense).await;
    let grain = new_category(&pool, company_id, "Grão", CategoryKind::Expense).await;
    run(
        &pool,
        &format!(
            "UPDATE finance.categories SET is_payroll = true WHERE id = '{wages}';
             UPDATE finance.categories SET system_key = 'grain_purchase' WHERE id = '{grain}'"
        ),
    )
    .await;
    let payable = async |category, amount| {
        let due = [("2026-01-10", amount, 0)];
        title(&pool, company_id, "payable", category, &due).await
    };
    let spent = async |amount, on, category| {
        entry(&pool, (company_id, bank), "out", amount, on, category).await
    };
    let across = [
        ("2025-08-31", 1, 0),
        ("2025-09-01", 100, 0),
        ("2026-04-30", 200, 0),
    ];
    title(&pool, company_id, "payable", energy, &across).await;
    let refunded = spent(4_000, "2025-12-01", energy).await;
    spent(1, "2026-05-01", energy).await;
    spent(1, "2025-12-01", wages).await;
    payable(wages, 1).await;
    payable(grain, 1).await;
    entry(&pool, (company_id, bank), "in", 1, "2025-12-01", energy).await;
    transfer(&pool, company_id, bank, cash, 1, "2025-12-01").await;
    title(
        &pool,
        company_id,
        "receivable",
        energy,
        &[("2026-01-10", 1, 0)],
    )
    .await;
    let (planted, removed, pay_slip) = (
        payable(energy, 1).await,
        payable(energy, 1).await,
        payable(energy, 1).await,
    );
    let (inputs, freight, own_freight, marked) = (
        payable(energy, 1).await,
        payable(energy, 1).await,
        payable(energy, 30_000).await,
        payable(energy, 1).await,
    );
    let half_paid = [("2026-01-10", 700, 500), ("2026-05-10", 900, 900)];
    let forgiven = [("2026-01-10", 700, 700), ("2026-05-10", 900, 900)];
    let undone_freight = title(&pool, company_id, "payable", energy, &forgiven).await;
    let undone_inputs = title(&pool, company_id, "payable", energy, &half_paid).await;
    run(
        &pool,
        &format!(
            "UPDATE finance.titles SET planting_id = gen_random_uuid() WHERE id = '{planted}';
             UPDATE finance.titles SET deleted_at = now() WHERE id = '{removed}';
             UPDATE finance.titles SET origin = 'employee_payment', origin_id = gen_random_uuid()
             WHERE id = '{pay_slip}';
             UPDATE finance.titles SET origin = 'input_purchase', origin_id = gen_random_uuid()
             WHERE id IN ('{inputs}', '{undone_inputs}');
             UPDATE finance.titles SET origin = 'freight', origin_id = gen_random_uuid()
             WHERE id IN ('{freight}', '{own_freight}', '{undone_freight}');
             INSERT INTO finance.freights
               (id, company_id, carrier_id, terms, company_pays, created_at)
             SELECT origin_id, company_id, gen_random_uuid(), 'fob', true, now()
             FROM finance.titles WHERE id IN ('{freight}', '{undone_freight}');
             INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at,
                freight_value, freight_id)
             SELECT gen_random_uuid(), company_id, gen_random_uuid(), '2026-01-05', category_id,
                    CASE WHEN id = '{freight}' THEN 'registered' ELSE 'canceled' END, now(), 1,
                    origin_id
             FROM finance.titles WHERE id IN ('{freight}', '{undone_freight}');
             INSERT INTO finance.input_purchases
               (id, company_id, supplier_id, purchased_on, category_id, status, created_at)
             SELECT origin_id, company_id, gen_random_uuid(), '2026-01-05', category_id,
                    CASE WHEN id = '{inputs}' THEN 'registered' ELSE 'reverted' END, now()
             FROM finance.titles WHERE id IN ('{inputs}', '{undone_inputs}');
             INSERT INTO finance.shareholder_bill_marks
               (id, company_id, title_id, partner_id, marked_by, marked_at)
             VALUES (gen_random_uuid(), '{company_id}', '{marked}', gen_random_uuid(),
                     gen_random_uuid(), now());
             INSERT INTO finance.expense_refunds
               (id, company_id, origin, origin_id, amount, refunded_on, created_at)
             VALUES (gen_random_uuid(), '{company_id}', 'transaction', '{refunded}', 1000,
                     '2026-01-02', now())"
        ),
    )
    .await;
    run(
        &pool,
        "DO $$ DECLARE name text; BEGIN
           FOR name IN SELECT conname FROM pg_constraint
             WHERE conrelid = 'finance.offsets'::regclass AND contype = 'c'
           LOOP EXECUTE format('ALTER TABLE finance.offsets DROP CONSTRAINT %I', name);
           END LOOP; END $$",
    )
    .await;
    for (purpose, amount, undone_at) in [
        ("creditor_forgave", 110, "NULL"),
        ("not_charged", 50, "NULL"),
        ("intercompany_not_charged", 30, "NULL"),
        ("reversal", 10, "NULL"),
        ("creditor_forgave", 300, "now()"),
    ] {
        run(
            &pool,
            &format!(
                "SET session_replication_role = replica;
                 WITH offset_row AS (
                   INSERT INTO finance.offsets
                     (id, company_id, amount, settled_on, created_at, deleted_at, purpose)
                   VALUES (gen_random_uuid(), '{company_id}', {amount}, '2026-01-20', now(),
                           {undone_at}, '{purpose}')
                   RETURNING id)
                 INSERT INTO finance.settlements
                   (id, company_id, title_id, installment_number, amount, interest, discount,
                    settled_on, created_at, deleted_at, kind, offset_id)
                 SELECT gen_random_uuid(), '{company_id}', '{undone_freight}', 1, {amount}, 0, 0,
                        '2026-01-20', now(), {undone_at}, 'offset', id FROM offset_row;
                 SET session_replication_role = origin;"
            ),
        )
        .await;
    }
    let (from, to) = (date("2025-09-01"), date("2026-04-30"));

    let found = find_general_expenses(&pool, company_id, from, to)
        .await
        .unwrap();
    let elsewhere = find_general_expenses(&pool, Uuid::now_v7(), from, to)
        .await
        .unwrap();

    assert_eq!(found, 100 + 200 + 4_000 + 30_000 - 1_000 + 500 + 500);
    assert_eq!(elsewhere, 0);
}

#[sqlx::test(migrations = false)]
async fn the_grain_withdrawn_equals_the_list_and_names_each_canceled_one(pool: PgPool) {
    let kit = prepare(&pool).await;
    let harvest = Uuid::now_v7();
    let (from, until) = window(6);
    let product_id = kit.soybean.id;
    let company = kit.company_id;
    let (other_company, other_product) = (Uuid::now_v7(), Uuid::now_v7());
    for (prefix, company_id, product) in [
        ("own", company, product_id),
        ("product", company, other_product),
        ("company", other_company, product_id),
    ] {
        run(
            &pool,
            &format!(
                "INSERT INTO finance.withdrawals
                   (id, company_id, movement_id, producer_id, product_id, quantity, withdrawn_on,
                    harvest_id, status, created_at)
                 SELECT uid('{company_id}', '{prefix}', n), '{company_id}',
                        uid('{company_id}', '{prefix}-movement', n), gen_random_uuid(),
                        '{product}', n * 1000, '{until}'::date - n * 3,
                        CASE WHEN n % 2 = 0 THEN '{harvest}'::uuid END,
                        (ARRAY['pending', 'priced', 'pending', 'canceled', 'reverted'])[1 + n % 5],
                        now()
                 FROM generate_series(0, 90) n WHERE n > 0;
                 INSERT INTO finance.withdrawal_charges (withdrawal_id, fee_per_sack, value)
                 SELECT id, 100, 100 FROM finance.withdrawals
                 WHERE company_id = '{company_id}' AND product_id = '{product}'
                   AND status = 'priced';"
            ),
        )
        .await;
    }
    let mut conn = pool.acquire().await.unwrap();

    for harvest_id in [None, Some(harvest)] {
        let found =
            find_withdrawn_by_month(&mut conn, company, product_id, harvest_id, from, until)
                .await
                .unwrap();

        let mut listed: BTreeMap<(NaiveDate, Option<Uuid>), i64> = BTreeMap::new();
        for status in ["pending", "priced", "canceled"] {
            let withdrawals = ListWithdrawalsUseCase::new(repositories(&pool), kit.ports.clone())
                .handle(
                    &kit.owner(),
                    ListWithdrawalsRequest {
                        page: None,
                        per_page: Some(100),
                        producer_id: None,
                        product_id: Some(product_id),
                        harvest_id,
                        status: Some(status.to_string()),
                        from: Some(from),
                        to: Some(until - Days::new(1)),
                        ticket_id: None,
                        movement_id: None,
                        partner_contract_id: None,
                        fee_exemption: None,
                        shareholder_with_fee: false,
                    },
                )
                .await
                .unwrap()
                .data;
            assert!(!withdrawals.is_empty());
            for withdrawal in withdrawals {
                let month = withdrawal.withdrawn_on().with_day(1).unwrap();
                let undone = (status == "canceled").then(|| withdrawal.movement_id());
                *listed.entry((month, undone)).or_default() += withdrawal.quantity();
            }
        }
        let found: BTreeMap<_, _> = found
            .into_iter()
            .map(|(month, undone, quantity)| ((month, undone), quantity))
            .collect();
        assert_eq!(found, listed);
    }
}
