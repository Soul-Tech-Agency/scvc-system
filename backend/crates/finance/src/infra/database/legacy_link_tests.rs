use std::sync::Arc;

use sqlx::PgPool;
use uuid::Uuid;

use super::commission_reversal_tests::{refused, rows, run};
use super::company_data_repository::PgCompanyDataRepository;
use super::export::export_company;
use super::legacy_link::{LegacyLinking, legacy_link_report, link_legacy_money};
use super::repositories as pg_repositories;
use super::testing::{migrate, reapply_after, revert_after};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{Kit, inbox};

const BEFORE: &str = "20270109120100";
const DOWN: &str =
    include_str!("../../../migrations/20270109130000_add_sale_allocation_legacy_links.down.sql");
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
             VALUES ('{category}', '{company}', 'Categoria {category}', 'income', now());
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

    /// Reverses the receivable and the commission for `code`.
    fn reversed(&self, code: &str) -> String {
        let offset = Uuid::now_v7();
        format!(
            "INSERT INTO finance.offsets
               (id, company_id, amount, settled_on, created_at, purpose, reason, reason_code)
             VALUES ('{offset}', '{0}', 1000, '2026-04-02', now(), 'reversal', 'Estorno', '{code}');
             INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, amount, interest, discount,
                settled_on, created_at, kind, offset_id)
             VALUES (gen_random_uuid(), '{0}', '{1}', 1, 1000, 0, 0, '2026-04-02', now(), 'offset',
                     '{offset}');
             UPDATE finance.installments SET settled = amount WHERE title_id = '{1}';
             UPDATE finance.titles SET reversed_by_offset_id = '{offset}' WHERE id = '{1}';
             INSERT INTO finance.commission_reversals
               (id, company_id, commission_id, amount, reason_code, reason, reversed_on, created_at)
             VALUES (gen_random_uuid(), '{0}', '{2}', 100, '{code}', 'Estorno', '2026-04-02',
                     now());
             UPDATE finance.commissions SET status = 'reversed' WHERE id = '{2}';",
            self.company, self.title, self.commission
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
async fn up_down_up_changes_no_money_and_links_nothing(pool: PgPool) {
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
async fn only_money_under_origin_sale_of_the_same_sale_and_company_is_linked(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let foreign = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let sibling = Sold::new(&pool, sold.company, SOLD).await;
    let (title, commission) = (Uuid::now_v7(), Uuid::now_v7());
    let own = [
        sold.receivable(title, "sale_allocation", sold.allocation),
        sold.earn(commission, "sale_allocation", sold.allocation),
    ]
    .concat();
    run(&pool, own).await.unwrap();

    for id in [foreign.title, sibling.title, title] {
        refused(&pool, sold.link(Some(id), None), "is not of the sale").await;
    }
    for id in [foreign.commission, sibling.commission, commission] {
        refused(&pool, sold.link(None, Some(id)), "is not of the sale").await;
    }
    let crossed = Sold {
        allocation: foreign.allocation,
        ..sibling
    };
    refused(
        &pool,
        crossed.link(Some(crossed.title), None),
        "sale_allocation_legacy_links_allocation_fkey",
    )
    .await;
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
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

type Money = (Uuid, Uuid, Option<Uuid>, Option<Uuid>, bool);

async fn allocation_money(pool: &PgPool) -> Vec<Money> {
    sqlx::query_as(
        "SELECT company_id, allocation_id, title_id, commission_id, reversed
         FROM finance.sale_allocation_money ORDER BY commission_id NULLS FIRST, title_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_view_reads_only_the_money_of_the_allocation(pool: PgPool) {
    migrate(&pool).await;
    let split = Sold::new(&pool, Uuid::now_v7(), SOLD / 2).await;
    let (title, commission) = (Uuid::now_v7(), Uuid::now_v7());
    let part = [
        split.receivable(title, "sale_allocation", split.allocation),
        split.earn(commission, "sale_allocation", split.allocation),
    ]
    .concat();
    run(&pool, part).await.unwrap();

    let expected: [Money; 2] = [
        (split.company, split.allocation, Some(title), None, false),
        (
            split.company,
            split.allocation,
            None,
            Some(commission),
            false,
        ),
    ];
    assert_eq!(allocation_money(&pool).await, expected);
}

#[sqlx::test(migrations = false)]
async fn the_view_reads_linked_money_marks_what_was_reversed_and_leaves_removed_titles_out(
    pool: PgPool,
) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    assert!(allocation_money(&pool).await.is_empty());
    sold.linked(&pool).await;
    let row =
        |title, commission, reversed| (sold.company, sold.allocation, title, commission, reversed);
    let linked: [Money; 2] = [
        row(Some(sold.title), None, false),
        row(None, Some(sold.commission), false),
    ];
    assert_eq!(allocation_money(&pool).await, linked);
    let removed = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let removal = [
        removed.link(Some(removed.title), None),
        format!(
            "UPDATE finance.titles SET deleted_at = now() WHERE id = '{}';",
            removed.title
        ),
    ]
    .concat();
    run(&pool, removal).await.unwrap();
    assert_eq!(allocation_money(&pool).await, linked);
    run(&pool, sold.reversed("sale_canceled")).await.unwrap();

    assert_eq!(
        allocation_money(&pool).await,
        [
            row(Some(sold.title), None, true),
            row(None, Some(sold.commission), true),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_view_leaves_canceled_commissions_out_own_and_linked(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let own = Uuid::now_v7();
    let both = [
        sold.link(None, Some(sold.commission)),
        sold.earn(own, "sale_allocation", sold.allocation),
    ]
    .concat();
    run(&pool, both).await.unwrap();
    assert_eq!(allocation_money(&pool).await.len(), 2);

    run(
        &pool,
        "UPDATE finance.commissions SET status = 'canceled'".to_string(),
    )
    .await
    .unwrap();

    assert!(allocation_money(&pool).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_export_carries_the_links_of_the_company_only(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    sold.linked(&pool).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD)
        .await
        .linked(&pool)
        .await;

    let files = export_company(&pool, sold.company).await.unwrap();

    let (_, bytes) = files
        .into_iter()
        .map(|entry| entry.into_parts())
        .find(|(path, _)| path == "financeiro/vinculos_legados_alocacoes_das_vendas.csv")
        .unwrap();
    let text = String::from_utf8(bytes).unwrap();
    assert_eq!(text.matches(&sold.allocation.to_string()).count(), 2);
    assert_eq!(text.trim_end().lines().count(), 3, "{text}");
    for money in [
        format!(";{};{};{};;", sold.allocation, sold.sale, sold.title),
        format!(";{};{};;{};", sold.allocation, sold.sale, sold.commission),
    ] {
        assert!(text.contains(&money), "{text}");
    }
}

/// The report's `resultado`, `motivo`, and `id` columns.
async fn report(pool: &PgPool) -> Vec<(String, String, Uuid)> {
    let bytes = legacy_link_report(pool).await.unwrap().csv().unwrap();
    String::from_utf8(bytes)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split(';').collect();
            (
                fields[0].to_string(),
                fields[1].to_string(),
                fields[8].parse().unwrap(),
            )
        })
        .collect()
}

async fn assert_not_linked(pool: &PgPool, ids: &[Uuid], reason: &str) {
    let rows = report(pool).await;
    for id in ids {
        let (result, why, _) = rows
            .iter()
            .find(|(_, _, row)| row == id)
            .unwrap_or_else(|| panic!("not listed: {reason}"));
        assert_eq!(result, "Não ligar", "{reason}");
        assert!(why.contains(reason), "{why}: {reason}");
    }
}

async fn linking(pool: &PgPool, approved: &str) -> LegacyLinking {
    link_legacy_money(pool, approved, false)
        .await
        .unwrap()
        .outcome
}

async fn code(pool: &PgPool) -> String {
    legacy_link_report(pool).await.unwrap().code()
}

#[sqlx::test(migrations = false)]
async fn the_approved_list_is_linked_once_and_no_money_changes(pool: PgPool) {
    migrate(&pool).await;
    let sold = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let undone = Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    run(&pool, undone.reversed("ticket_reversed"))
        .await
        .unwrap();
    let before = money(&pool).await;
    let approved = code(&pool).await;
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());

    assert_eq!(linking(&pool, &approved).await, LegacyLinking::Linked(4));
    let links = rows(&pool, "sale_allocation_legacy_links").await;
    assert_eq!(
        linking(&pool, &approved).await,
        LegacyLinking::NothingToLink
    );

    assert_eq!(rows(&pool, "sale_allocation_legacy_links").await, links);
    assert_eq!(money(&pool).await, before);
    let mut expected: Vec<Money> = Vec::new();
    for (part, reversed) in [(&sold, false), (&undone, true)] {
        expected.push((
            part.company,
            part.allocation,
            Some(part.title),
            None,
            reversed,
        ));
        expected.push((
            part.company,
            part.allocation,
            None,
            Some(part.commission),
            reversed,
        ));
    }
    let mut read = allocation_money(&pool).await;
    read.sort();
    expected.sort();
    assert_eq!(read, expected);
    assert!(
        report(&pool)
            .await
            .iter()
            .all(|(result, _, _)| result == "Já ligada")
    );
}

#[sqlx::test(migrations = false)]
async fn any_change_after_the_approval_links_nothing(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let sold = Sold::new(&pool, company, SOLD).await;
    let paid = format!(
        "UPDATE finance.installments SET settled = 400 WHERE title_id = '{}';",
        sold.title
    );
    let unmatched = sold.receivable(Uuid::now_v7(), "sale", Uuid::now_v7());

    for change in [paid, unmatched] {
        let approved = code(&pool).await;
        run(&pool, change).await.unwrap();
        assert_eq!(linking(&pool, &approved).await, LegacyLinking::ListChanged);
    }
    let approved = code(&pool).await;
    Sold::new(&pool, company, SOLD).await;
    assert_eq!(linking(&pool, &approved).await, LegacyLinking::ListChanged);

    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn two_runs_at_once_link_the_list_once(pool: PgPool) {
    migrate(&pool).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let approved = code(&pool).await;

    let (first, second) = tokio::join!(linking(&pool, &approved), linking(&pool, &approved));

    let runs = [first, second];
    assert!(runs.contains(&LegacyLinking::Linked(2)), "{runs:?}");
    assert!(runs.contains(&LegacyLinking::NothingToLink), "{runs:?}");
    assert_eq!(rows(&pool, "sale_allocation_legacy_links").await.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_rehearsal_does_everything_and_keeps_nothing(pool: PgPool) {
    migrate(&pool).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD / 2).await;
    let report = legacy_link_report(&pool).await.unwrap();
    assert_eq!(report.counts().into_values().collect::<Vec<_>>(), [2, 2]);

    let rehearsal = link_legacy_money(&pool, &report.code(), true)
        .await
        .unwrap();

    assert_eq!(rehearsal.outcome, LegacyLinking::Linked(2));
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
    assert_eq!(
        linking(&pool, &report.code()).await,
        LegacyLinking::Linked(2)
    );
}

#[sqlx::test(migrations = false)]
async fn a_sale_being_written_makes_the_run_give_up_and_link_nothing(pool: PgPool) {
    migrate(&pool).await;
    Sold::new(&pool, Uuid::now_v7(), SOLD).await;
    let approved = code(&pool).await;
    let mut writing = pool.begin().await.unwrap();
    sqlx::query("UPDATE finance.sales SET version = version + 1")
        .execute(&mut *writing)
        .await
        .unwrap();

    let refused = link_legacy_money(&pool, &approved, false).await;

    assert!(refused.is_err());
    writing.commit().await.unwrap();
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn what_belongs_to_no_current_part_is_listed_with_its_reason_and_never_linked(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    let split = Sold::new(&pool, company, SOLD / 2).await;
    let typed = Sold::new(&pool, company, SOLD).await;
    let removed = Sold::new(&pool, company, SOLD).await;
    let moved = Sold::new(&pool, company, SOLD).await;
    let changed = Sold::new(&pool, company, SOLD).await;
    let dropped = Sold::new(&pool, company, SOLD).await;
    let (lost, waiting, void) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    let contract = split.contract;
    let bare = |sale: Uuid, status: &str| {
        format!(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, product_id, quantity, sold_on,
                occurred_at, contract_id, status, created_at)
             VALUES ('{sale}', '{company}', gen_random_uuid(), 'exit', gen_random_uuid(), {SOLD},
                     '2026-03-20', now(), '{contract}', '{status}', now());
             INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at)
             VALUES (gen_random_uuid(), '{company}', '{sale}', '{contract}', {SOLD}, 1, now());"
        )
    };
    let setup = [
        changed.reversed("buyer_changed"),
        changed.receivable(lost, "sale", Uuid::now_v7()),
        format!(
            "UPDATE finance.sale_allocations SET ended_at = now(), end_reason = 'replaced'
             WHERE id = '{}';
             UPDATE finance.sales SET contract_id = NULL WHERE id = '{}';
             UPDATE finance.titles SET deleted_at = now() WHERE id = '{}';
             UPDATE finance.commissions SET brokerage_id = '{}' WHERE id = '{}';
             UPDATE finance.commissions SET status = 'canceled' WHERE id = '{}';",
            typed.allocation,
            typed.sale,
            removed.title,
            split.brokerage,
            moved.commission,
            dropped.commission,
        ),
        bare(waiting, "pending"),
        bare(void, "canceled"),
    ]
    .concat();
    run(&pool, setup).await.unwrap();

    for (ids, reason) in [
        (vec![split.title, split.commission], "está dividida"),
        (vec![typed.title, typed.commission], "em nenhum contrato"),
        (vec![removed.title], "foi excluída"),
        (vec![moved.commission], "não está mais"),
        (
            vec![changed.title, changed.commission],
            "por uma mudança na venda",
        ),
        (vec![lost], "não foi encontrada"),
        (vec![waiting], "sem conta nem comissão"),
        (vec![void], "venda foi cancelada"),
        (vec![dropped.commission], "comissão foi cancelada"),
    ] {
        assert_not_linked(&pool, &ids, reason).await;
    }
    let approved = code(&pool).await;
    assert_eq!(linking(&pool, &approved).await, LegacyLinking::Linked(3));
    let mut linked: Vec<Uuid> = sqlx::query_scalar(
        "SELECT COALESCE(title_id, commission_id) FROM finance.sale_allocation_legacy_links",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    linked.sort();
    let mut expected = [moved.title, dropped.title, removed.commission];
    expected.sort();
    assert_eq!(linked, expected);
}

#[sqlx::test(migrations = false)]
async fn rows_that_contradict_each_other_are_listed_and_stop_every_link(pool: PgPool) {
    migrate(&pool).await;
    let company = Uuid::now_v7();
    Sold::new(&pool, company, SOLD).await;
    let doubled = Sold::new(&pool, company, SOLD).await;
    let crossed = Sold::new(&pool, company, SOLD).await;
    let setup = [
        doubled.receivable(Uuid::now_v7(), "sale_allocation", doubled.allocation),
        doubled.earn(Uuid::now_v7(), "sale_allocation", doubled.allocation),
        format!(
            "UPDATE finance.sales SET contract_id = NULL WHERE id = '{}';",
            crossed.sale
        ),
    ]
    .concat();
    run(&pool, setup).await.unwrap();

    assert_not_linked(
        &pool,
        &[doubled.title, doubled.commission],
        "outra conta ou comissão ativa",
    )
    .await;
    assert_not_linked(
        &pool,
        &[crossed.title, crossed.commission],
        "não é o da parte inteira",
    )
    .await;
    let approved = code(&pool).await;
    assert_eq!(linking(&pool, &approved).await, LegacyLinking::Refused(4));
    assert!(rows(&pool, "sale_allocation_legacy_links").await.is_empty());
}
