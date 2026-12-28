use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use super::commission_reversal_tests::{refused, rows, run};
use super::company_data_repository::PgCompanyDataRepository;
use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, inbox};

const BEFORE: &str = "20270110120000";
const UP: &str =
    include_str!("../../../migrations/20270111120000_add_sale_allocation_legacy_links.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20270111120000_add_sale_allocation_legacy_links.down.sql");
const SOLD: i64 = 600_000;
const MONEY: [&str; 4] = ["sales", "sale_allocations", "titles", "commissions"];

/// A sale of 600 kg with one allocation, one `sale` receivable and one `sale` commission, as SQL.
struct Sold {
    company: Uuid,
    contract: Uuid,
    brokerage: Uuid,
    category: Uuid,
    sale: Uuid,
    allocation: Uuid,
    title: Uuid,
    commission: Uuid,
}

fn literal(id: Option<Uuid>) -> String {
    id.map_or_else(|| "NULL".to_string(), |id| format!("'{id}'"))
}

impl Sold {
    async fn new(pool: &PgPool, company: Uuid, allocated: i64) -> Self {
        let sold = Self {
            company,
            contract: Uuid::now_v7(),
            brokerage: Uuid::now_v7(),
            category: Uuid::now_v7(),
            sale: Uuid::now_v7(),
            allocation: Uuid::now_v7(),
            title: Uuid::now_v7(),
            commission: Uuid::now_v7(),
        };
        let Self {
            contract,
            brokerage,
            category,
            sale,
            allocation,
            ..
        } = &sold;
        let whole = literal((allocated == SOLD).then_some(*contract));
        let base = format!(
            "INSERT INTO finance.contracts
               (id, company_id, kind, partner_id, product_id, harvest_id, quantity, pricing,
                price_per_sack, payment_modality, delivery_from, delivery_until, created_at)
             VALUES ('{contract}', '{company}', 'sale', gen_random_uuid(), gen_random_uuid(),
                     gen_random_uuid(), 60000000, 'fixed', 11000, 'on_delivery', '2026-01-01',
                     '2026-06-30', now());
             INSERT INTO finance.brokerages
               (id, company_id, contract_id, broker_id, rate_kind, rate_value, created_at)
             VALUES ('{brokerage}', '{company}', '{contract}', gen_random_uuid(), 'per_sack', 10,
                     now());
             INSERT INTO finance.categories (id, company_id, name, kind, created_at)
             VALUES ('{category}', '{company}', 'Categoria Exemplo', 'income', now());
             INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on,
                occurred_at, contract_id, status, created_at)
             VALUES ('{sale}', '{company}', gen_random_uuid(), 'exit', gen_random_uuid(), {SOLD},
                     '2026-03-20', now(), {whole}, 'priced', now());
             INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at)
             VALUES ('{allocation}', '{company}', '{sale}', '{contract}', {allocated}, 1, now());"
        );
        let money = [
            base,
            sold.receivable(sold.title, "sale", sold.sale),
            sold.earn(sold.commission, "sale", sold.sale),
        ]
        .concat();
        run(pool, money).await.unwrap();
        sold
    }

    fn receivable(&self, id: Uuid, origin: &str, origin_id: Uuid) -> String {
        format!(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ('{id}', '{0}', 'receivable', gen_random_uuid(), 'Venda de grão', '{1}',
                     '{origin}', '{origin_id}', now());
             INSERT INTO finance.installments
               (title_id, company_id, number, due_on, amount, settled)
             VALUES ('{id}', '{0}', 1, '2026-05-10', 1000, 0);",
            self.company, self.category
        )
    }

    fn earn(&self, id: Uuid, origin: &str, origin_id: Uuid) -> String {
        format!(
            "INSERT INTO finance.commissions
               (id, company_id, brokerage_id, origin, origin_id, earned_on, rate_kind, rate_value,
                value, status, created_at)
             VALUES ('{id}', '{}', '{}', '{origin}', '{origin_id}', '2026-03-20', 'per_sack', 10,
                     100, 'earned', now());",
            self.company, self.brokerage
        )
    }

    fn link(&self, title: Option<Uuid>, commission: Option<Uuid>) -> String {
        format!(
            "INSERT INTO finance.sale_allocation_legacy_links
               (id, company_id, allocation_id, sale_id, title_id, commission_id, created_at)
             VALUES (gen_random_uuid(), '{}', '{}', '{}', {}, {}, now());",
            self.company,
            self.allocation,
            self.sale,
            literal(title),
            literal(commission)
        )
    }

    async fn linked(&self, pool: &PgPool) {
        let both = [
            self.link(Some(self.title), None),
            self.link(None, Some(self.commission)),
        ]
        .concat();
        run(pool, both).await.unwrap();
    }
}

async fn money(pool: &PgPool) -> Vec<Vec<String>> {
    let mut money = Vec::new();
    for table in MONEY {
        money.push(rows(pool, table).await);
    }
    money
}

async fn exists(pool: &PgPool) -> bool {
    sqlx::query_scalar("SELECT to_regclass('finance.sale_allocation_legacy_links') IS NOT NULL")
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn up_down_up_changes_no_money_accepts_a_split_sale_and_links_nothing(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    Sold::new(&pool, company, SOLD).await;
    let split = Sold::new(&pool, company, SOLD / 2).await;
    let part = [
        split.receivable(Uuid::now_v7(), "sale_allocation", split.allocation),
        split.earn(Uuid::now_v7(), "sale_allocation", split.allocation),
    ]
    .concat();
    run(&pool, part).await.unwrap();
    let before = money(&pool).await;

    revert_after(&pool, BEFORE).await;

    assert!(!exists(&pool).await);
    assert_eq!(money(&pool).await, before);

    reapply_after(&pool, BEFORE).await;

    assert_eq!(money(&pool).await, before);
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_up_refuses_sales_that_disagree_with_their_allocations_and_changes_nothing(
    pool: PgPool,
) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let whole = Sold::new(&pool, company, SOLD).await;
    let split = Sold::new(&pool, company, SOLD / 2).await;
    revert_after(&pool, BEFORE).await;
    let before = money(&pool).await;

    for (broken, with) in [
        (
            format!(
                "UPDATE finance.sales SET contract_id = NULL WHERE id = '{}';",
                whole.sale
            ),
            "1 sales whose contract is not the one",
        ),
        (
            format!(
                "UPDATE finance.sales SET contract_id = '{}' WHERE id = '{}';",
                split.contract, split.sale
            ),
            "1 sales whose contract is not the one",
        ),
        (
            whole.receivable(Uuid::now_v7(), "sale_allocation", whole.allocation),
            "1 whole allocations with receivables under both origins",
        ),
        (
            whole.earn(Uuid::now_v7(), "sale_allocation", whole.allocation),
            "1 whole allocations with commissions under both origins",
        ),
    ] {
        refused(&pool, [broken.as_str(), UP].concat(), with).await;

        assert!(!exists(&pool).await);
        assert_eq!(money(&pool).await, before);
    }
}

#[sqlx::test(migrations = false)]
async fn a_link_is_insert_only_and_unique_per_receivable_and_commission(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    sold.linked(&pool).await;

    for (sql, with) in [
        (
            "UPDATE finance.sale_allocation_legacy_links SET created_at = now()".to_string(),
            "is not allowed",
        ),
        (
            "DELETE FROM finance.sale_allocation_legacy_links".to_string(),
            "is not allowed",
        ),
        (
            "TRUNCATE finance.sale_allocation_legacy_links".to_string(),
            "is not allowed",
        ),
        (
            sold.link(Some(sold.title), None),
            "sale_allocation_legacy_links_title_key",
        ),
        (
            sold.link(None, Some(sold.commission)),
            "sale_allocation_legacy_links_commission_key",
        ),
        (
            sold.link(None, None),
            "sale_allocation_legacy_links_one_check",
        ),
        (
            sold.link(Some(sold.title), Some(sold.commission)),
            "sale_allocation_legacy_links_one_check",
        ),
    ] {
        refused(&pool, sql, with).await;
    }
    assert_eq!(rows(&pool, "sale_allocation_legacy_links").await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_link_stays_inside_its_company_and_sale(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let foreign = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let other_sale = Sold {
        allocation: foreign.allocation,
        ..Sold::new(&pool, sold.company, SOLD).await
    };

    for (sql, with) in [
        (
            sold.link(Some(foreign.title), None),
            "sale_allocation_legacy_links_title_fkey",
        ),
        (
            sold.link(None, Some(foreign.commission)),
            "is not of the company",
        ),
        (
            other_sale.link(Some(other_sale.title), None),
            "sale_allocation_legacy_links_allocation_fkey",
        ),
    ] {
        refused(&pool, sql, with).await;
    }
}

#[sqlx::test(migrations = false)]
async fn the_down_refuses_while_a_link_exists(pool: PgPool) {
    migrate(&pool).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD)
        .await
        .linked(&pool)
        .await;

    refused(&pool, DOWN.to_string(), "does not go back").await;

    assert_eq!(rows(&pool, "sale_allocation_legacy_links").await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn the_company_purge_removes_its_links_and_keeps_another_ones(pool: PgPool) {
    migrate(&pool).await;
    let kit = Kit::new();
    Sold::new(&pool, kit.company_id, SOLD)
        .await
        .linked(&pool)
        .await;
    let kept = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    kept.linked(&pool).await;

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        pg_repositories(&pool).unit_of_work.clone(),
        kit.storage.clone(),
    )
    .handle(
        &kit.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    let links = rows(&pool, "sale_allocation_legacy_links").await;
    assert_eq!(links.len(), 2);
    assert!(
        links
            .iter()
            .all(|link| link.contains(&kept.company.to_string()))
    );
    for table in MONEY {
        assert_eq!(rows(&pool, table).await.len(), 1, "{table}");
    }
}
