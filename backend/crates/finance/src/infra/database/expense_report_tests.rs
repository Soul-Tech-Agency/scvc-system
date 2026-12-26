use std::time::Duration;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, Caller};
use sqlx::PgPool;
use uuid::Uuid;

use super::installment_backfill::{backfill_installment_companies, installments_without_company};
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::expense_report_repository::{
    ExpenseLine, ExpenseRange,
};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::category::report::{
    CategoryReportRequest, CategoryReportUseCase,
};
use crate::application::usecases::expense_report::tests::Books;
use crate::application::usecases::expense_report::{
    ExpenseReportRequest, ExpenseReportResponse, ExpenseReportUseCase,
};
use crate::application::usecases::fixtures::{Kit, date};
use crate::enterprise::entities::settlement::SettlementKind;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const TODAY: &str = "2026-11-07";

fn system_change(entity_id: Uuid) -> Changes {
    Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        entity_id,
    ))
}

/// Writes the fake's books to Postgres through the unit of work (removed categories are
/// written live first, then removed, as the use cases do), so both answer from the same rows.
/// Offsets are written directly, without their barter contract: the test database drops the
/// offset foreign key, which the report never reads.
pub(super) async fn mirror(pool: &PgPool, repositories: &Repositories, kit: &Kit) {
    let (accounts, categories, titles, settlements, transactions) = {
        let state = kit.store.state();
        (
            state.accounts.clone(),
            state.categories.clone(),
            state.titles.clone(),
            state.settlements.clone(),
            state.transactions.clone(),
        )
    };
    let mut first = system_change(kit.company_id);
    first.accounts = accounts.iter().cloned().map(Stored::New).collect();
    first.categories = categories
        .iter()
        .map(|category| {
            let mut live = category.clone();
            if live.is_removed() {
                live = crate::enterprise::entities::category::Category::restore(
                    crate::enterprise::entities::category::CategoryRecord {
                        id: live.id(),
                        company_id: live.company_id(),
                        name: live.name().to_string(),
                        kind: live.kind(),
                        system_key: live.system_key(),
                        is_payroll: live.is_payroll(),
                        created_at: live.created_at(),
                        deleted_at: None,
                    },
                )
                .unwrap();
            }
            Stored::New(live)
        })
        .collect();
    assert!(repositories.unit_of_work.commit(first).await.unwrap());

    let mut second = system_change(kit.company_id);
    second.titles = titles.iter().cloned().map(Stored::New).collect();
    second.transactions = transactions.iter().cloned().map(Stored::New).collect();
    second.settlements = settlements
        .iter()
        .filter(|settlement| matches!(settlement.kind(), SettlementKind::Payment { .. }))
        .cloned()
        .map(Stored::New)
        .collect();
    assert!(repositories.unit_of_work.commit(second).await.unwrap());

    sqlx::query(
        "ALTER TABLE finance.settlements DROP CONSTRAINT IF EXISTS settlements_offset_id_fkey",
    )
    .execute(pool)
    .await
    .unwrap();
    for settlement in settlements
        .iter()
        .filter(|settlement| matches!(settlement.kind(), SettlementKind::Offset { .. }))
    {
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, deleted_at, kind, offset_id)
             VALUES ($1, $2, $3, $4, $5, 0, 0, $6, now(), $7, 'offset', $8)",
        )
        .bind(settlement.id())
        .bind(settlement.company_id())
        .bind(settlement.title_id())
        .bind(settlement.installment_number())
        .bind(settlement.amount())
        .bind(settlement.settled_on())
        .bind(settlement.deleted_at())
        .bind(settlement.offset_id())
        .execute(pool)
        .await
        .unwrap();
    }
    for category in categories.iter().filter(|category| category.is_removed()) {
        sqlx::query("UPDATE finance.categories SET deleted_at = $2 WHERE id = $1")
            .bind(category.id())
            .bind(category.deleted_at())
            .execute(pool)
            .await
            .unwrap();
    }
}

/// Every shape the report classifies: visible and removed categories, payroll by origin and by
/// category (also removed), outside categories (one renamed), a look-alike, offsets, removed
/// rows, several payees and manual lançamentos.
pub(super) fn rich(kit: &Kit) {
    let books = Books::new(kit);
    let energy = books.system("Energia");
    let fuel = books.system("Combustível");
    let mut grain = books.system("Compra de grão");
    grain.rename("Grãos comprados").unwrap();
    books.update(&grain);
    let withheld = books.system("Impostos retidos");
    let lookalike = books.category("Compra de grão", false);
    let salaries = books.category("Salários e encargos", true);
    let mut old_salaries = books.category("Salários antigos", true);
    let mut old = books.category("Arrendamento antigo", false);
    let shop = books.payee("Loja");
    let coop = books.payee("Cooperativa");
    let worker = books.payee("Funcionária");

    for (on, amount) in [
        ("2026-03-10", 2_000),
        ("2026-02-10", 1_500),
        ("2025-03-10", 900),
    ] {
        let bill = books.payable(&energy, shop, TitleOrigin::Manual, &[(on, amount)]);
        books.pay(&bill, amount, 30, 10, on);
    }
    let swap = books.payable(
        &fuel,
        coop,
        TitleOrigin::Manual,
        &[("2026-03-15", 5_000), ("2026-04-15", 5_000)],
    );
    books.offset(&swap, 4_000, "2026-03-16");
    books.pay(&swap, 1_000, 0, 0, "2026-03-17");
    let wage = books.payable(
        &energy,
        worker,
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-31", 3_000)],
    );
    books.pay(&wage, 1_000, 0, 0, "2026-03-31");
    books.offset(&wage, 2_000, "2026-02-27");
    let in_grain = books.payable(
        &grain,
        coop,
        TitleOrigin::EmployeePayment(Uuid::now_v7()),
        &[("2026-03-05", 700)],
    );
    books.pay(&in_grain, 700, 0, 0, "2026-03-05");
    let purchase = books.payable(&grain, coop, TitleOrigin::Manual, &[("2026-03-06", 80_000)]);
    books.pay(&purchase, 80_000, 0, 0, "2026-03-06");
    books.spend(&withheld, 1_200, "2026-02-11");
    books.spend(&lookalike, 300, "2026-03-12");
    books.spend(&salaries, 5_000, "2026-03-05");
    books.spend(&salaries, 4_000, "2025-03-05");
    books.spend(&old_salaries, 600, "2026-03-07");
    books.spend(&old, 250, "2026-03-08");
    books.spend(&fuel, 75, "2026-03-31");
    let nameless = books.payable_to(&fuel, None, TitleOrigin::Manual, &[("2026-03-20", 640)]);
    books.pay(&nameless, 400, 0, 0, "2026-03-20");
    let gone = books.payable(&energy, shop, TitleOrigin::Manual, &[("2026-03-10", 999)]);
    books.pay(&gone, 999, 0, 0, "2026-03-10");
    books.remove_title(&gone);
    let reversed = books.pay(&swap, 333, 0, 0, "2026-03-18");
    books.remove_settlement(&reversed);
    let undone = books.spend(&energy, 444, "2026-03-19");
    books.remove_transaction(&undone);
    old_salaries.remove().unwrap();
    books.update(&old_salaries);
    old.remove().unwrap();
    books.update(&old);
}

fn sorted(mut lines: Vec<ExpenseLine>) -> Vec<ExpenseLine> {
    lines.sort_by_key(|line| (line.category_id, line.payroll, line.payee_id));
    lines
}

fn range(from: &str, to: &str) -> ExpenseRange {
    ExpenseRange {
        from: date(from),
        to: date(to),
    }
}

pub(super) async fn answer(
    repositories: &Repositories,
    kit: &Kit,
    actor: &Actor,
    from: &str,
    to: &str,
) -> ExpenseReportResponse {
    ExpenseReportUseCase::new(repositories.clone(), kit.ports.clone())
        .handle_on(
            actor,
            ExpenseReportRequest {
                from: date(from),
                to: date(to),
            },
            date(TODAY),
        )
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_statements_answer_what_the_fake_answers_on_one_fixture(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = pg_repositories(&pool);
    mirror(&pool, &pg, &kit).await;

    for (from, to) in [
        ("2026-03-01", "2026-03-31"),
        ("2026-02-01", "2026-02-28"),
        ("2025-03-01", "2025-03-31"),
        ("2025-01-01", "2026-12-31"),
        ("2026-03-10", "2026-03-10"),
    ] {
        for with_due in [true, false] {
            let fake = kit
                .repositories
                .expense_report
                .sums(kit.company_id, range(from, to), with_due)
                .await
                .unwrap();
            let real = pg
                .expense_report
                .sums(kit.company_id, range(from, to), with_due)
                .await
                .unwrap();
            assert_eq!(sorted(real), sorted(fake), "{from}..{to} due={with_due}");
        }
    }

    let reader = kit.member(&["finance_report:read", "title:read"]);
    for actor in [kit.owner(), reader, kit.member(&["finance_report:read"])] {
        assert_eq!(
            answer(&pg, &kit, &actor, "2026-03-01", "2026-03-31").await,
            answer(&kit.repositories, &kit, &actor, "2026-03-01", "2026-03-31").await
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_category_report_agrees_on_every_category_not_moved_ac_15(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = pg_repositories(&pool);
    mirror(&pool, &pg, &kit).await;

    let report = answer(&pg, &kit, &kit.owner(), "2026-03-01", "2026-03-31").await;
    let categories = CategoryReportUseCase::new(pg.clone())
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

    for name in ["Combustível", "Compra de grão"] {
        let old = categories
            .iter()
            .find(|line| line.category.name() == name)
            .unwrap();
        let new = report
            .categories
            .iter()
            .find(|line| line.category_name == name)
            .unwrap();
        assert_eq!(
            (new.amounts.paid, new.amounts.due),
            (old.done, old.due),
            "{name}"
        );
    }
    let energy = categories
        .iter()
        .find(|line| line.category.name() == "Energia")
        .unwrap();
    let new_energy = report
        .categories
        .iter()
        .find(|line| line.category_name == "Energia")
        .unwrap();
    assert_eq!(
        (new_energy.amounts.paid, new_energy.amounts.due),
        (energy.done - 1_000, energy.due - 3_000),
        "the payroll title in Energia moves to Pessoal"
    );
    assert!(
        report
            .categories
            .iter()
            .all(|line| line.category_name != "Salários antigos")
    );
}

#[sqlx::test(migrations = false)]
async fn the_payroll_flag_is_the_single_payroll_definition(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = pg_repositories(&pool);
    mirror(&pool, &pg, &kit).await;

    let disagreeing: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles t
         JOIN finance.categories c ON c.id = t.category_id
         WHERE (t.origin = 'employee_payment' OR c.is_payroll)
               <> EXISTS (SELECT 1 FROM finance.payroll_titles p WHERE p.title_id = t.id)",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let payroll: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.payroll_titles")
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(disagreeing, 0);
    assert_eq!(payroll, 2);
}

#[sqlx::test(migrations = false)]
async fn one_scan_per_range_equals_one_bucketed_scan_d3_3(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = pg_repositories(&pool);
    mirror(&pool, &pg, &kit).await;

    let ranges = [
        range("2026-03-01", "2026-03-31"),
        range("2026-02-01", "2026-02-28"),
        range("2025-03-01", "2025-03-31"),
    ];
    let single: Vec<(i32, i64)> = sqlx::query_as(
        "WITH paid AS (
           SELECT s.settled_on AS on_date, s.amount + s.interest - s.discount AS amount
           FROM finance.settlements s
           JOIN finance.titles t ON t.id = s.title_id
           JOIN finance.categories c ON c.id = t.category_id
           WHERE s.company_id = $1 AND s.deleted_at IS NULL AND t.deleted_at IS NULL
             AND t.kind = 'payable' AND c.kind = 'expense'
           UNION ALL
           SELECT x.occurred_on, x.amount
           FROM finance.transactions x
           JOIN finance.categories c ON c.id = x.category_id
           WHERE x.company_id = $1 AND x.deleted_at IS NULL AND x.direction = 'out'
             AND x.origin = 'manual' AND c.kind = 'expense'
         )
         SELECT CASE WHEN on_date BETWEEN $2 AND $3 THEN 0
                     WHEN on_date BETWEEN $4 AND $5 THEN 1
                     ELSE 2 END AS bucket,
                SUM(amount)::bigint
         FROM paid
         WHERE on_date BETWEEN $6 AND $3
           AND (on_date BETWEEN $2 AND $3 OR on_date BETWEEN $4 AND $5 OR on_date BETWEEN $6 AND $7)
         GROUP BY 1 ORDER BY 1",
    )
    .bind(kit.company_id)
    .bind(ranges[0].from)
    .bind(ranges[0].to)
    .bind(ranges[1].from)
    .bind(ranges[1].to)
    .bind(ranges[2].from)
    .bind(ranges[2].to)
    .fetch_all(&pool)
    .await
    .unwrap();

    let mut per_range = Vec::new();
    for (bucket, dates) in ranges.iter().enumerate() {
        let paid: i64 = pg
            .expense_report
            .sums(kit.company_id, *dates, false)
            .await
            .unwrap()
            .iter()
            .map(|line| line.paid)
            .sum();
        per_range.push((i32::try_from(bucket).unwrap(), paid));
    }
    assert_eq!(single, per_range);
}

#[sqlx::test(migrations = false)]
async fn another_companys_rows_never_count(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    rich(&kit);
    let pg = pg_repositories(&pool);
    mirror(&pool, &pg, &kit).await;
    let before = answer(&pg, &kit, &kit.owner(), "2026-03-01", "2026-03-31").await;

    let other = Kit::new();
    rich(&other);
    mirror(&pool, &pg, &other).await;

    assert_eq!(
        answer(&pg, &kit, &kit.owner(), "2026-03-01", "2026-03-31").await,
        before
    );
}

async fn stored_title(repositories: &Repositories, company_id: Uuid, category_id: Uuid) -> Title {
    let title = Title::new(TitleDraft {
        company_id,
        kind: TitleKind::Payable,
        partner_id: Some(Uuid::now_v7()),
        description: "Conta",
        category_id,
        origin: TitleOrigin::Manual,
        installments: vec![
            InstallmentDraft {
                due_on: date("2026-03-10"),
                amount: 1_000,
            },
            InstallmentDraft {
                due_on: date("2026-04-10"),
                amount: 2_000,
            },
        ],
    })
    .unwrap();
    let mut changes = system_change(title.id());
    changes.titles = vec![Stored::New(title.clone())];
    assert!(repositories.unit_of_work.commit(changes).await.unwrap());
    title
}

async fn companies_of(pool: &PgPool, title_id: Uuid) -> Vec<Option<Uuid>> {
    sqlx::query_scalar(
        "SELECT company_id FROM finance.installments WHERE title_id = $1 ORDER BY number",
    )
    .bind(title_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_unit_of_work_fills_company_id_on_insert_and_on_update(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let pg = pg_repositories(&pool);
    Books::new(&kit);
    mirror(&pool, &pg, &kit).await;
    let category = kit.category("Energia");

    let title = stored_title(&pg, kit.company_id, category.id()).await;
    assert_eq!(
        companies_of(&pool, title.id()).await,
        [Some(kit.company_id), Some(kit.company_id)]
    );

    let found = pg
        .titles
        .find(kit.company_id, title.id())
        .await
        .unwrap()
        .unwrap();
    let mut changes = system_change(title.id());
    changes.titles = vec![Stored::Changed(found)];
    assert!(pg.unit_of_work.commit(changes).await.unwrap());
    assert_eq!(
        companies_of(&pool, title.id()).await,
        [Some(kit.company_id), Some(kit.company_id)]
    );
}

#[sqlx::test(migrations = false)]
async fn an_installment_naming_another_company_is_refused(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let pg = pg_repositories(&pool);
    Books::new(&kit);
    mirror(&pool, &pg, &kit).await;
    let title = stored_title(&pg, kit.company_id, kit.category("Energia").id()).await;

    let refused = sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         VALUES ($1, $2, 3, '2026-05-10', 100, 0)",
    )
    .bind(title.id())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await
    .unwrap_err();

    assert_eq!(
        refused
            .as_database_error()
            .and_then(|error| error.code())
            .as_deref(),
        Some("23503")
    );
}

#[sqlx::test(migrations = false)]
async fn the_backfill_fills_every_installment_and_can_run_again(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    let pg = pg_repositories(&pool);
    Books::new(&kit);
    mirror(&pool, &pg, &kit).await;
    let category = kit.category("Energia");
    let mut titles = Vec::new();
    for _ in 0..3 {
        titles.push(stored_title(&pg, kit.company_id, category.id()).await);
    }
    let other = Kit::new();
    Books::new(&other);
    mirror(&pool, &pg, &other).await;
    titles.push(stored_title(&pg, other.company_id, other.category("Energia").id()).await);
    sqlx::query("UPDATE finance.installments SET company_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(installments_without_company(&pool).await.unwrap(), 8);

    let first = backfill_installment_companies(&pool, 3, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(first.updated, 8);
    assert_eq!(first.batches, 3);
    assert_eq!(first.left_without_company, 0);
    for (title, company_id) in titles.iter().zip([
        kit.company_id,
        kit.company_id,
        kit.company_id,
        other.company_id,
    ]) {
        assert_eq!(
            companies_of(&pool, title.id()).await,
            [Some(company_id), Some(company_id)]
        );
    }

    let again = backfill_installment_companies(&pool, 10_000, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!((again.updated, again.left_without_company), (0, 0));
}

/// ADR 0020 D5-3: R1 filters installments by the title's company; after the backfill, the
/// statement switched to `i.company_id` answers the same due figures on one fixture.
#[sqlx::test(migrations = false)]
async fn the_due_by_the_title_company_equals_the_due_by_the_installment_company_d5_3(pool: PgPool) {
    type Row = (Uuid, bool, Option<Uuid>, i64);
    async fn due_rows(
        pool: &PgPool,
        sql: &str,
        company_id: Uuid,
        from: &str,
        to: &str,
    ) -> Vec<Row> {
        let mut rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(sql.to_string()))
            .bind(company_id)
            .bind(date(from))
            .bind(date(to))
            .fetch_all(pool)
            .await
            .unwrap();
        rows.sort();
        rows
    }
    migrate(&pool).await;
    let pg = pg_repositories(&pool);
    let kit = Kit::new();
    rich(&kit);
    mirror(&pool, &pg, &kit).await;
    let other = Kit::new();
    rich(&other);
    mirror(&pool, &pg, &other).await;
    let by_installment = super::expense_report_repository::INSTALLMENTS.replace(
        "AND t.company_id = $1",
        "AND i.company_id = $1 AND t.company_id = i.company_id",
    );
    assert_ne!(
        by_installment,
        super::expense_report_repository::INSTALLMENTS
    );
    let ranges = [
        ("2026-03-01", "2026-03-31"),
        ("2025-01-01", "2026-12-31"),
        ("2026-03-10", "2026-03-10"),
    ];
    let mut before = Vec::new();
    for (from, to) in ranges {
        before.push(
            due_rows(
                &pool,
                super::expense_report_repository::INSTALLMENTS,
                kit.company_id,
                from,
                to,
            )
            .await,
        );
    }
    assert!(
        before.iter().any(|rows| !rows.is_empty()),
        "the fixture has due rows"
    );
    sqlx::query("UPDATE finance.installments SET company_id = NULL")
        .execute(&pool)
        .await
        .unwrap();
    for ((from, to), expected) in ranges.iter().zip(&before) {
        assert_eq!(
            &due_rows(
                &pool,
                super::expense_report_repository::INSTALLMENTS,
                kit.company_id,
                from,
                to
            )
            .await,
            expected,
            "the join filter does not wait for the backfill: {from}..{to}"
        );
    }

    let report = backfill_installment_companies(&pool, 10_000, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(report.left_without_company, 0);

    for ((from, to), expected) in ranges.iter().zip(&before) {
        assert_eq!(
            &due_rows(&pool, &by_installment, kit.company_id, from, to).await,
            expected,
            "{from}..{to}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_expand_keeps_old_installments_and_adds_a_valid_index_and_an_unchecked_key(
    pool: PgPool,
) {
    const EXPAND: i64 = 20_261_107_130_000;
    let mut outbox = sqlx::migrate!("../../app/migrations");
    outbox.dangerous_set_table_name("outbox._sqlx_migrations");
    outbox.create_schema("outbox");
    outbox.run(&pool).await.unwrap();
    let mut before = sqlx::migrate!();
    before.migrations = std::borrow::Cow::Owned(
        before
            .migrations
            .iter()
            .filter(|migration| migration.version < EXPAND)
            .cloned()
            .collect(),
    );
    before.run(&pool).await.unwrap();
    let (company, category, title) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    for statement in [
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($2, $1, 'Energia', 'expense', now())",
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, created_at)
         VALUES ($3, $1, 'payable', $1, 'Conta', $2, 'manual', now())",
        "INSERT INTO finance.installments (title_id, number, due_on, amount, settled)
         VALUES ($3, 1, '2026-03-10', 1000, 0), ($3, 2, '2026-04-10', 2000, 500)",
    ] {
        sqlx::query(statement)
            .bind(company)
            .bind(category)
            .bind(title)
            .execute(&pool)
            .await
            .unwrap();
    }

    crate::migrate(&pool).await.unwrap();

    let kept: Vec<(i16, i64, i64, Option<Uuid>)> = sqlx::query_as(
        "SELECT number, amount, settled, company_id FROM finance.installments
         WHERE title_id = $1 ORDER BY number",
    )
    .bind(title)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(kept, [(1, 1_000, 0, None), (2, 2_000, 500, None)]);
    let index_valid: bool = sqlx::query_scalar(
        "SELECT x.indisvalid FROM pg_index x JOIN pg_class i ON i.oid = x.indexrelid
         WHERE i.relname = 'titles_id_company_key'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let constraints: Vec<(String, String, bool, String)> = sqlx::query_as(
        "SELECT conname::text, contype::text, convalidated, confdeltype::text
         FROM pg_constraint
         WHERE conname IN ('titles_id_company_key', 'installments_title_company_fkey')
         ORDER BY conname",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(index_valid);
    assert_eq!(
        constraints,
        [
            (
                "installments_title_company_fkey".to_string(),
                "f".to_string(),
                false,
                "a".to_string()
            ),
            (
                "titles_id_company_key".to_string(),
                "u".to_string(),
                true,
                " ".to_string()
            ),
        ]
    );
}

/// ADR 0020 D4-1: every insert into the installments table in the workspace sources, tests
/// included, names `company_id`. The only exceptions are old-shape fixtures of migration tests
/// that run before the column exists, counted per file so a new one fails.
#[test]
fn every_installment_insert_names_company_id() {
    let backend = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let old_shape: &[(&str, usize)] = &[
        ("crates/finance/src/infra/database/tests.rs", 3),
        (
            "crates/finance/src/infra/database/expense_report_tests.rs",
            1,
        ),
        ("app/src/adapters/finance_operation_directory.rs", 1),
    ];
    let mut files = Vec::new();
    let mut pending = vec![backend.join("crates"), backend.join("app")];
    if backend.join("tests").exists() {
        pending.push(backend.join("tests"));
    }
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "target") {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                files.push(path);
            }
        }
    }
    let needle = ["INSERT INTO finance", ".installments"].concat();
    let mut missing: Vec<(String, usize)> = Vec::new();
    let mut seen = 0;
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();
        let mut lacking = 0;
        for (at, _) in text.match_indices(&needle) {
            seen += 1;
            let rest = &text[at + needle.len()..];
            let columns = rest
                .find('(')
                .and_then(|open| {
                    rest[open..]
                        .find(')')
                        .map(|close| &rest[open..open + close])
                })
                .unwrap_or("");
            if !columns.contains("company_id") {
                lacking += 1;
            }
        }
        if lacking > 0 {
            let relative = path
                .strip_prefix(&backend)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            missing.push((relative, lacking));
        }
    }
    missing.sort();
    let mut expected: Vec<(String, usize)> = old_shape
        .iter()
        .map(|(path, count)| (path.to_string(), *count))
        .collect();
    expected.sort();
    assert!(seen > 0);
    assert_eq!(missing, expected);
}
