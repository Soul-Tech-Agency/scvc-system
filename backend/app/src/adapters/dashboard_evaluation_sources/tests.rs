use std::sync::LazyLock;

use chrono::NaiveDate;
use dashboard::{EvaluationSources, FinanceFigures, HarvestCalendar, ProductCatalog, StockFigures};
use shared_kernel::now;
use sqlx::PgConnection;
use sqlx::postgres::PgPoolOptions;

use super::*;
use crate::middleware::tests::logs;

const LIMIT: Duration = Duration::from_millis(7_000);

async fn one_connection(pool: &PgPool) -> PgPool {
    inventory::migrate(pool).await.unwrap();
    finance::migrate(pool).await.unwrap();
    PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_millis(300))
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap()
}

fn call(time_limit: Duration) -> SourceCall {
    SourceCall {
        company_id: Uuid::now_v7(),
        time_limit,
    }
}

async fn executed(snapshot: &mut Snapshot) -> (i64, String) {
    sqlx::query_as(
        "SELECT COALESCE(SUM(generic_plans + custom_plans), 0)::bigint,
                current_setting('statement_timeout')
         FROM pg_prepared_statements
         WHERE statement NOT LIKE '%pg_prepared_statements%'
           AND statement NOT LIKE '%set_config%'
           AND statement NOT LIKE '%SAVEPOINT%'",
    )
    .fetch_one(&mut *snapshot.transaction)
    .await
    .unwrap()
}

async fn two_statements(conn: &mut PgConnection, _: Uuid) -> Result<i32, RepositoryError> {
    sqlx::query("SELECT 1").execute(&mut *conn).await?;
    Ok(sqlx::query_scalar("SELECT 2").fetch_one(conn).await?)
}

async fn sleeps(conn: &mut PgConnection, _: Uuid) -> Result<(), RepositoryError> {
    sqlx::query("SELECT pg_sleep(5)").execute(conn).await?;
    Ok(())
}

async fn overflows(conn: &mut PgConnection, _: Uuid) -> Result<i64, RepositoryError> {
    Ok(
        sqlx::query_scalar("SELECT (9223372036854775807::numeric + 1)::bigint")
            .fetch_one(conn)
            .await?,
    )
}

macro_rules! assert_one_statement {
    ($snapshot:ident, $method:ident($($argument:expr),*)) => {{
        let (before, _) = executed(&mut $snapshot).await;
        let _ = $snapshot.$method(call(LIMIT) $(, $argument)*).await.unwrap();
        let (after, timeout) = executed(&mut $snapshot).await;
        assert_eq!(after - before, 1, stringify!($method));
        assert_eq!(timeout, "7s", stringify!($method));
    }};
}

#[sqlx::test(migrations = false)]
async fn every_port_call_is_one_statement_on_the_snapshot_and_keeps_its_timeout(pool: PgPool) {
    let pool = one_connection(&pool).await;
    let mut snapshot = DashboardEvaluationSources::new(pool.clone())
        .begin(now())
        .await
        .unwrap();
    assert!(pool.acquire().await.is_err());
    let ids = [Uuid::now_v7(), Uuid::now_v7()];
    let today = NaiveDate::from_ymd_opt(2026, 12, 24).unwrap();
    let grain = [ThirdPartyGrain {
        product_id: ids[0],
        owner_id: ids[1],
        quantity: 60_000,
    }];

    assert_one_statement!(snapshot, account_balance(None));
    assert_one_statement!(snapshot, cards_owed());
    assert_one_statement!(snapshot, has_credit_card());
    assert_one_statement!(snapshot, titles_totals(Some(today), today));
    assert_one_statement!(snapshot, open_contracts(&ids, &ids));
    assert_one_statement!(snapshot, unsigned_contracts());
    assert_one_statement!(snapshot, positions(&ids, &ids));
    assert_one_statement!(snapshot, shareholder_ids());
    assert_one_statement!(snapshot, receiving_capacity(&grain));
    assert_one_statement!(snapshot, board_prices(&ids));
    assert_one_statement!(snapshot, stock(None, StockOwner::ThirdParties, &ids, &ids));
    assert_one_statement!(snapshot, closed_harvests());
    assert_one_statement!(snapshot, negative_balances(&ids));
    assert_one_statement!(snapshot, third_party_grain());
    assert_one_statement!(snapshot, harvests(&ids));
    assert_one_statement!(snapshot, harvests_in_progress("soybean", today));
    assert_one_statement!(snapshot, products(&ids));
    assert_one_statement!(snapshot, grain_products());

    let window = MonthWindow {
        from: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        until: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
    };
    assert_one_statement!(snapshot, interest_and_discounts(window, false));
    assert_one_statement!(snapshot, account_balances());
    assert_one_statement!(snapshot, open_by_due(today, window.until));
}

#[sqlx::test(migrations = false)]
async fn the_count_sees_a_source_that_runs_a_second_statement(pool: PgPool) {
    let mut snapshot = DashboardEvaluationSources::new(pool)
        .begin(now())
        .await
        .unwrap();
    let (before, _) = executed(&mut snapshot).await;
    let limit = call(LIMIT);

    async fn run(snapshot: &mut Snapshot, limit: SourceCall) -> Result<i32, UseCaseError> {
        source_call!(snapshot, limit, two_statements)
    }
    run(&mut snapshot, limit).await.unwrap();

    assert_eq!(executed(&mut snapshot).await.0 - before, 2);
}

const STATEMENTS_AROUND_A_CALL: usize = 3;

static EVERY_THREAD_KEEPS_DEBUG_ON: LazyLock<tracing::Dispatch> = LazyLock::new(|| {
    tracing::Dispatch::new(
        tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(std::io::sink)
            .finish(),
    )
});

macro_rules! logged_statements {
    ($call:expr) => {{
        LazyLock::force(&EVERY_THREAD_KEEPS_DEBUG_ON);
        let captured = logs::Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .with_writer(move || writer.clone())
            .finish();
        let _guard = tracing::subscriber::set_default(subscriber);
        tracing::callsite::rebuild_interest_cache();
        let _ = $call.await.unwrap();
        captured.text().matches("sqlx::query").count()
    }};
}

#[sqlx::test(migrations = false)]
async fn a_chart_statement_planned_for_its_own_window_is_also_one(pool: PgPool) {
    let pool = one_connection(&pool).await;
    let mut snapshot = DashboardEvaluationSources::new(pool)
        .begin(now())
        .await
        .unwrap();
    let id = Uuid::now_v7();
    let window = MonthWindow {
        from: NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(),
        until: NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
    };
    async fn two(snapshot: &mut Snapshot, limit: SourceCall) -> Result<i32, UseCaseError> {
        source_call!(snapshot, limit, two_statements)
    }

    let one = STATEMENTS_AROUND_A_CALL + 1;
    let limit = call(LIMIT);
    assert_eq!(logged_statements!(two(&mut snapshot, limit)), one + 1);
    assert_eq!(logged_statements!(snapshot.account_balances(limit)), one);
    for account_id in [None, Some(id)] {
        let logged = logged_statements!(snapshot.account_months(limit, account_id, window));
        assert_eq!(logged, one);
    }
    for kind in [CategoryKind::Income, CategoryKind::Expense] {
        let logged = logged_statements!(snapshot.categories_by_month(limit, kind, window));
        assert_eq!(logged, one);
    }
    let logged = logged_statements!(snapshot.category_by_month(limit, id, window));
    assert_eq!(logged, one);
}

#[sqlx::test(migrations = false)]
async fn jit_is_off_only_inside_the_evaluation(pool: PgPool) {
    let pool = one_connection(&pool).await;
    sqlx::query("SET jit = on").execute(&pool).await.unwrap();

    for commits in [false, true] {
        let mut snapshot = DashboardEvaluationSources::new(pool.clone())
            .begin(now())
            .await
            .unwrap();
        snapshot.account_balances(call(LIMIT)).await.unwrap();
        async fn overflow(snapshot: &mut Snapshot, limit: SourceCall) -> Result<i64, UseCaseError> {
            source_call!(snapshot, limit, overflows)
        }
        assert!(overflow(&mut snapshot, call(LIMIT)).await.is_err());
        let inside: String = sqlx::query_scalar("SHOW jit")
            .fetch_one(&mut *snapshot.transaction)
            .await
            .unwrap();
        assert_eq!(inside, "off");
        if commits {
            snapshot.transaction.commit().await.unwrap();
        } else {
            drop(snapshot);
        }

        let returned: String = sqlx::query_scalar("SHOW jit")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(returned, "on");
    }
}

#[sqlx::test(migrations = false)]
async fn a_source_that_fails_or_is_too_slow_leaves_the_next_call_working(pool: PgPool) {
    let pool = one_connection(&pool).await;
    let mut snapshot = DashboardEvaluationSources::new(pool.clone())
        .begin(now())
        .await
        .unwrap();

    async fn slow(snapshot: &mut Snapshot, limit: SourceCall) -> Result<(), UseCaseError> {
        source_call!(snapshot, limit, sleeps)
    }
    async fn too_large(snapshot: &mut Snapshot, limit: SourceCall) -> Result<i64, UseCaseError> {
        source_call!(snapshot, limit, overflows)
    }
    for limit in [Duration::from_millis(100), Duration::ZERO] {
        let canceled = slow(&mut snapshot, call(limit)).await.unwrap_err();
        assert!(
            matches!(
                &canceled,
                UseCaseError::Repository(RepositoryError::Conflict(code)) if code == "contention"
            ),
            "{canceled:?}"
        );
        assert_eq!(snapshot.unsigned_contracts(call(LIMIT)).await.unwrap(), 0);
    }
    assert!(too_large(&mut snapshot, call(LIMIT)).await.is_err());
    assert_eq!(
        snapshot.negative_balances(call(LIMIT), &[]).await.unwrap(),
        0
    );

    drop(snapshot);
    let returned: String = sqlx::query_scalar("SHOW statement_timeout")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(returned, "0");
}

#[sqlx::test(migrations = false)]
async fn every_call_reads_the_same_read_only_moment(pool: PgPool) {
    let single = one_connection(&pool).await;
    let mut snapshot = DashboardEvaluationSources::new(single)
        .begin(now())
        .await
        .unwrap();
    let company_id = Uuid::now_v7();
    let limit = SourceCall {
        company_id,
        time_limit: LIMIT,
    };
    assert!(snapshot.grain_products(limit).await.unwrap().is_empty());

    sqlx::query(
        "INSERT INTO inventory.products
           (id, company_id, name, normalized_name, category, subcategory, unit, created_at)
         VALUES ($1, $2, 'Soja', 'soja', 'grain', 'soybean', 'kilogram', now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();

    assert!(snapshot.grain_products(limit).await.unwrap().is_empty());
    let settings: (String, String) = sqlx::query_as(
        "SELECT current_setting('transaction_isolation'), current_setting('transaction_read_only')",
    )
    .fetch_one(&mut *snapshot.transaction)
    .await
    .unwrap();
    assert_eq!(settings, ("repeatable read".to_string(), "on".to_string()));
    let mut later = DashboardEvaluationSources::new(pool)
        .begin(now())
        .await
        .unwrap();
    assert_eq!(later.grain_products(limit).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = false)]
async fn the_wait_for_a_connection_is_bounded(pool: PgPool) {
    let busy = PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*pool.connect_options()).clone())
        .await
        .unwrap();
    let _held = busy.acquire().await.unwrap();
    let sources = DashboardEvaluationSources {
        pool: busy.clone(),
        connection_wait: Duration::from_millis(100),
    };

    let started = std::time::Instant::now();
    assert!(sources.open(now()).await.is_err());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn only_a_grain_product_keeps_its_crop() {
    let summary = |category: &str| inventory::ProductSummary {
        id: Uuid::now_v7(),
        name: "Soja".to_string(),
        category: category.to_string(),
        subcategory: Some("soybean".to_string()),
        unit: "kilogram".to_string(),
        package_grams: None,
    };

    assert_eq!(
        product(summary("grain")).unwrap().crop.as_deref(),
        Some("soybean")
    );
    assert_eq!(product(summary("seed")).unwrap().crop, None);
}

#[sqlx::test(migrations = false)]
async fn the_board_price_is_the_one_at_the_evaluations_moment(pool: PgPool) {
    finance::migrate(&pool).await.unwrap();
    let limit = call(LIMIT);
    let product_id = Uuid::now_v7();
    let midnight = DateTime::parse_from_rfc3339("2026-12-25T03:00:00Z")
        .unwrap()
        .to_utc();
    let before = midnight - chrono::TimeDelta::seconds(1);
    for (price, effective_at) in [(12_000_i64, before), (13_000, midnight)] {
        sqlx::query(
            "INSERT INTO finance.board_prices
               (id, company_id, product_id, price_per_sack, effective_at, created_at)
             VALUES ($1, $2, $3, $4, $5, now())",
        )
        .bind(Uuid::now_v7())
        .bind(limit.company_id)
        .bind(product_id)
        .bind(price)
        .bind(effective_at)
        .execute(&pool)
        .await
        .unwrap();
    }
    let sources = DashboardEvaluationSources::new(pool);

    for (at, price) in [(before, 12_000), (midnight, 13_000)] {
        let mut session = sources.open(at).await.unwrap();
        let prices = session.board_prices(limit, &[product_id]).await.unwrap();
        assert_eq!(prices[&product_id], price);
        let capacity = session.receiving_capacity(limit, &[]).await.unwrap();
        assert_eq!(capacity.total, Some(0));
    }
}

#[sqlx::test(migrations = false)]
async fn the_accounts_balance_is_reused_only_for_its_own_company(pool: PgPool) {
    finance::migrate(&pool).await.unwrap();
    let limit = call(LIMIT);
    let mut snapshot = DashboardEvaluationSources::new(pool)
        .begin(now())
        .await
        .unwrap();
    snapshot
        .account_balance(limit, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.accounts_balance, Some((limit.company_id, 0)));

    for (company_id, total) in [(Uuid::now_v7(), 0), (limit.company_id, 70_000)] {
        snapshot.accounts_balance = Some((company_id, 70_000));
        let capacity = snapshot.receiving_capacity(limit, &[]).await.unwrap();
        assert_eq!(capacity.total, Some(total));
    }
}
