use shared_kernel::events::ActionPerformed;
use shared_kernel::{Caller, PageRequest};
use sqlx::{AssertSqlSafe, PgPool};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::queries::find_sales;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::company_data_repository::CompanyDataRepository;
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::contract::list::{
    ListContractsRequest, ListContractsResponse, ListContractsUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const UP: &str =
    include_str!("../../../migrations/20261211120000_add_offsets_sale_company_fkey.up.sql");
const DOWN: &str =
    include_str!("../../../migrations/20261211120000_add_offsets_sale_company_fkey.down.sql");

struct Pg {
    pool: PgPool,
    kit: Kit,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        Self {
            pool: pool.clone(),
            kit: Kit::new(),
            repositories: pg_repositories(pool),
        }
    }

    fn company(&self) -> Uuid {
        self.kit.company_id
    }

    async fn contract(&self, kind: ContractKind, pricing: Pricing, count: i64) -> Contract {
        let contract = Contract::new(
            self.company(),
            ContractTerms {
                kind,
                partner_id: match kind {
                    ContractKind::Sale => self.kit.buyer,
                    ContractKind::Purchase => self.kit.producer,
                },
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: sacks(count),
                pricing,
                premium: None,
                payment_modality: match pricing {
                    Pricing::ToBeFixed => PaymentModality::OnFixation,
                    Pricing::Fixed(_) => PaymentModality::OnDelivery,
                },
                payment_term_days: matches!(pricing, Pricing::ToBeFixed).then_some(0),
                payment_due_on: None,
                delivery_from: date("2026-01-01"),
                delivery_until: date("2026-06-30"),
                notes: None,
            },
        )
        .unwrap();
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "contract",
            contract.id(),
        ));
        changes.contracts.push(Stored::New(contract.clone()));
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
        contract
    }

    async fn sale_contract(&self, count: i64) -> Contract {
        self.contract(ContractKind::Sale, Pricing::ToBeFixed, count)
            .await
    }

    async fn sale(&self, quantity: i64, mirror: Option<Uuid>, status: &str) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.sales
               (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
                sold_on, occurred_at, harvest_id, contract_id, status, created_at)
             VALUES ($1, $2, $3, 'exit', $4, $5, $6, '2026-03-20', now(), $7, $8, $9, now())",
        )
        .bind(id)
        .bind(self.company())
        .bind(Uuid::now_v7())
        .bind(self.kit.buyer)
        .bind(self.kit.soybean.id)
        .bind(quantity)
        .bind(self.kit.harvest.id)
        .bind(mirror)
        .bind(status)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn allocation(
        &self,
        sale_id: Uuid,
        contract_id: Uuid,
        quantity: i64,
        position: i16,
        ended: bool,
    ) -> Uuid {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.sale_allocations
               (id, company_id, sale_id, contract_id, quantity, position, created_at,
                ended_at, end_reason)
             VALUES ($1, $2, $3, $4, $5, $6, now(),
                     CASE WHEN $7 THEN now() END, CASE WHEN $7 THEN 'replaced' END)",
        )
        .bind(id)
        .bind(self.company())
        .bind(sale_id)
        .bind(contract_id)
        .bind(quantity)
        .bind(position)
        .bind(ended)
        .execute(&self.pool)
        .await
        .unwrap();
        id
    }

    async fn item(
        &self,
        sale_id: Uuid,
        line: i16,
        quantity: i64,
        price: Option<i64>,
        allocation_id: Option<Uuid>,
    ) {
        sqlx::query(
            "INSERT INTO finance.sale_items
               (sale_id, line, quantity, price_per_sack, value, allocation_id)
             VALUES ($1, $2, $3, $4, $4 * $3 / 60000, $5)",
        )
        .bind(sale_id)
        .bind(line)
        .bind(quantity)
        .bind(price)
        .bind(allocation_id)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn whole(&self, contract_id: Uuid, items: &[(i64, Option<i64>)], status: &str) -> Uuid {
        let quantity = items.iter().map(|(quantity, _)| quantity).sum();
        let sale = self.sale(quantity, Some(contract_id), status).await;
        let allocation = self.allocation(sale, contract_id, quantity, 1, false).await;
        for (line, (quantity, price)) in (1..).zip(items) {
            self.item(sale, line, *quantity, *price, Some(allocation))
                .await;
        }
        sale
    }

    async fn purchase(&self, contract_id: Uuid, quantity: i64, status: &str) {
        let id = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.purchases
               (id, company_id, producer_id, product_id, quantity, purchased_on, harvest_id,
                contract_id, status, created_at)
             VALUES ($1, $2, $3, $4, $5, '2026-03-20', $6, $7, $8, now())",
        )
        .bind(id)
        .bind(self.company())
        .bind(self.kit.producer)
        .bind(self.kit.soybean.id)
        .bind(quantity)
        .bind(self.kit.harvest.id)
        .bind(contract_id)
        .bind(status)
        .execute(&self.pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.purchase_items (purchase_id, line, quantity, price_per_sack, value)
             VALUES ($1, 1, $2, 6000, $2 * 6000 / 60000)",
        )
        .bind(id)
        .bind(quantity)
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn list(&self, complete: Option<&str>) -> ListContractsResponse {
        ListContractsUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                ListContractsRequest {
                    page: None,
                    per_page: Some(100),
                    kind: None,
                    partner_id: None,
                    product_id: None,
                    harvest_id: None,
                    payment_modality: None,
                    status: None,
                    number: None,
                    broker_id: None,
                    signed: None,
                    complete: complete.map(str::to_string),
                },
            )
            .await
            .unwrap()
    }
}

type Legacy = (Uuid, i64, i64, Option<i64>, i64);

async fn legacy_totals(pool: &PgPool, company_id: Uuid) -> Vec<Legacy> {
    sqlx::query_as(
        "SELECT s.contract_id,
                SUM(i.quantity)::bigint,
                COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0)::bigint,
                ROUND(SUM(i.quantity::numeric * i.price_per_sack)
                  FILTER (WHERE i.price_per_sack IS NOT NULL)
                  / NULLIF(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NOT NULL), 0))::bigint,
                COALESCE(SUM(i.quantity) FILTER (WHERE i.price_per_sack IS NULL), 0)::bigint
         FROM finance.sales s
         JOIN finance.sale_items i ON i.sale_id = s.id
         WHERE s.company_id = $1 AND s.contract_id IS NOT NULL AND s.status <> 'canceled'
         GROUP BY s.contract_id ORDER BY s.contract_id",
    )
    .bind(company_id)
    .fetch_all(pool)
    .await
    .unwrap()
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[sqlx::test(migrations = false)]
async fn sales_with_one_whole_allocation_give_todays_contract_figures(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.sale_contract(1_000).await;
    let second = pg.sale_contract(100).await;
    pg.whole(
        first.id(),
        &[(sacks(60), Some(13_000)), (sacks(40), None)],
        "pending",
    )
    .await;
    pg.whole(first.id(), &[(sacks(10), Some(12_000))], "canceled")
        .await;
    pg.whole(first.id(), &[(sacks(30), Some(12_500))], "reverted")
        .await;
    pg.whole(second.id(), &[(sacks(120), Some(13_100))], "priced")
        .await;
    let legacy = legacy_totals(&pool, pg.company()).await;

    let totals = pg
        .repositories
        .contracts
        .totals(pg.company(), &[first.id(), second.id()])
        .await
        .unwrap();

    let mut through_allocations: Vec<Legacy> = totals
        .iter()
        .map(|(id, totals)| {
            (
                *id,
                totals.delivered,
                totals.priced_quantity,
                totals.average_price,
                totals.unpriced_delivered,
            )
        })
        .collect();
    through_allocations.sort();
    assert_eq!(through_allocations, legacy);
    assert_eq!(totals[&first.id()].delivered, sacks(130));
    let groups = pg
        .repositories
        .contracts
        .aggregate(pg.company(), &ContractFilter::default())
        .await
        .unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].to_move.quantity, sacks(1_000 - 130));
    assert_eq!(groups[0].to_move.unpriced_quantity, sacks(1_000 - 130));
}

#[sqlx::test(migrations = false)]
async fn a_split_sale_delivers_each_share_to_its_own_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let seven = pg.sale_contract(1_000).await;
    let eight = pg.sale_contract(1_000).await;
    let gone = pg.sale_contract(1_000).await;
    let ticket = pg.sale(78_720_000, None, "pending").await;
    let to_seven = pg
        .allocation(ticket, seven.id(), 19_819_800, 1, false)
        .await;
    let to_eight = pg
        .allocation(ticket, eight.id(), 58_900_200, 2, false)
        .await;
    pg.allocation(ticket, gone.id(), 19_819_800, 3, true).await;
    pg.item(ticket, 1, 19_819_800, Some(13_000), Some(to_seven))
        .await;
    pg.item(ticket, 2, 58_900_200, None, Some(to_eight)).await;

    let totals = pg
        .repositories
        .contracts
        .totals(pg.company(), &[seven.id(), eight.id(), gone.id()])
        .await
        .unwrap();

    assert_eq!(totals[&seven.id()].delivered, 19_819_800);
    assert_eq!(totals[&seven.id()].priced_quantity, 19_819_800);
    assert_eq!(totals[&seven.id()].unpriced_delivered, 0);
    assert_eq!(totals[&eight.id()].delivered, 58_900_200);
    assert_eq!(totals[&eight.id()].unpriced_delivered, 58_900_200);
    assert_eq!(totals[&gone.id()].delivered, 0);
    for contract in [&seven, &eight] {
        assert!(
            pg.repositories
                .contracts
                .in_use(pg.company(), contract.id())
                .await
                .unwrap()
        );
        assert_eq!(
            pg.repositories
                .contracts
                .sale_buyers(pg.company(), contract.id())
                .await
                .unwrap(),
            [pg.kit.buyer]
        );
        let listed = pg
            .repositories
            .sales
            .list(
                pg.company(),
                &SaleFilter {
                    contract_id: Some(contract.id()),
                    ..SaleFilter::default()
                },
                &PageRequest::new(None, None).unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(listed.total, 1);
        assert_eq!(listed.items[0].id(), ticket);
        let of_contract = pg
            .repositories
            .sales
            .of_contract(pg.company(), contract.id())
            .await
            .unwrap();
        assert_eq!(of_contract.len(), 1);
    }
    assert!(
        !pg.repositories
            .contracts
            .in_use(pg.company(), gone.id())
            .await
            .unwrap()
    );
    assert!(
        pg.repositories
            .sales
            .of_contract(pg.company(), gone.id())
            .await
            .unwrap()
            .is_empty()
    );
    let waiting_seven = pg
        .repositories
        .sales
        .awaiting_fixation(pg.company(), seven.id())
        .await
        .unwrap();
    let waiting_eight = pg
        .repositories
        .sales
        .awaiting_fixation(pg.company(), eight.id())
        .await
        .unwrap();
    assert!(waiting_seven.is_empty());
    assert_eq!(waiting_eight.len(), 1);
    let loaded = pg
        .repositories
        .sales
        .find(pg.company(), ticket)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.unallocated_quantity(), 0);
    assert!(loaded.whole_allocation().is_none());
}

#[sqlx::test(migrations = false)]
async fn the_complete_filter_agrees_with_the_answered_flag_on_both_kinds(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let full = pg.sale_contract(100).await;
    pg.whole(full.id(), &[(sacks(100), None)], "pending").await;
    let over = pg.sale_contract(100).await;
    pg.whole(over.id(), &[(sacks(70), None)], "priced").await;
    pg.whole(over.id(), &[(sacks(40), None)], "reverted").await;
    let canceled = pg.sale_contract(100).await;
    pg.whole(canceled.id(), &[(sacks(100), None)], "canceled")
        .await;
    let ended = pg.sale_contract(100).await;
    let moved = pg.sale(sacks(100), None, "pending").await;
    pg.allocation(moved, ended.id(), sacks(100), 1, true).await;
    pg.item(moved, 1, sacks(100), None, None).await;
    let bought = pg
        .contract(ContractKind::Purchase, Pricing::Fixed(6_000), 100)
        .await;
    pg.purchase(bought.id(), sacks(100), "priced").await;
    let undone = pg
        .contract(ContractKind::Purchase, Pricing::Fixed(6_000), 100)
        .await;
    pg.purchase(undone.id(), sacks(100), "canceled").await;
    pg.purchase(undone.id(), sacks(30), "priced").await;

    let all = pg.list(None).await;
    let complete = pg.list(Some("true")).await;
    let incomplete = pg.list(Some("false")).await;

    let flagged = |wanted: bool| {
        sorted(
            all.data
                .iter()
                .filter(|view| view.figures.complete == wanted)
                .map(|view| view.contract.id())
                .collect(),
        )
    };
    let ids = |response: &ListContractsResponse| {
        sorted(
            response
                .data
                .iter()
                .map(|view| view.contract.id())
                .collect(),
        )
    };
    assert_eq!(
        flagged(true),
        sorted(vec![full.id(), over.id(), bought.id()])
    );
    assert_eq!(ids(&complete), flagged(true));
    assert_eq!(complete.meta.total, 3);
    assert_eq!(ids(&incomplete), flagged(false));
    assert_eq!(incomplete.meta.total, 3);
    let over_view = all
        .data
        .iter()
        .find(|view| view.contract.id() == over.id())
        .unwrap();
    assert!(over_view.figures.over_delivered);
    assert_eq!(over_view.figures.delivered, sacks(110));
    for complete in [true, false] {
        let contracted: i64 = pg
            .repositories
            .contracts
            .aggregate(
                pg.company(),
                &ContractFilter {
                    complete: Some(complete),
                    ..ContractFilter::default()
                },
            )
            .await
            .unwrap()
            .iter()
            .map(|group| group.contracted.quantity)
            .sum();
        assert_eq!(contracted, sacks(300));
    }
}

#[sqlx::test(migrations = false)]
async fn find_sales_answers_the_version_and_the_buyers_every_allocated_contract_accepts(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let first = pg
        .contract(ContractKind::Sale, Pricing::Fixed(13_000), 1_000)
        .await;
    let second = pg
        .contract(ContractKind::Sale, Pricing::Fixed(13_000), 1_000)
        .await;
    for (contract_id, partner_id) in [
        (first.id(), pg.kit.supplier),
        (second.id(), pg.kit.supplier),
        (first.id(), pg.kit.carrier),
    ] {
        sqlx::query(
            "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
             VALUES ($1, $2, $3, now())",
        )
        .bind(contract_id)
        .bind(partner_id)
        .bind(pg.company())
        .execute(&pool)
        .await
        .unwrap();
    }
    let split = pg.sale(sacks(100), None, "pending").await;
    let one = pg.allocation(split, first.id(), sacks(40), 1, false).await;
    let two = pg.allocation(split, second.id(), sacks(60), 2, false).await;
    pg.item(split, 1, sacks(40), None, Some(one)).await;
    pg.item(split, 2, sacks(60), None, Some(two)).await;
    let free = pg.sale(sacks(10), None, "pending").await;
    pg.item(free, 1, sacks(10), None, None).await;
    let moved_sale = pg.whole(first.id(), &[(sacks(5), None)], "pending").await;
    UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSaleRequest {
                id: moved_sale,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(second.id()),
            },
        )
        .await
        .unwrap();

    let summaries = find_sales(&pool, pg.company(), &[split, free, moved_sale])
        .await
        .unwrap();

    let of = |id: Uuid| summaries.iter().find(|summary| summary.id == id).unwrap();
    assert_eq!(
        sorted(of(split).contract_buyer_ids.clone()),
        sorted(vec![pg.kit.buyer, pg.kit.supplier])
    );
    assert!(of(free).contract_buyer_ids.is_empty());
    assert_eq!(of(split).version, 0);
    assert_eq!(of(moved_sale).version, 1);
    assert_eq!(
        sorted(of(moved_sale).contract_buyer_ids.clone()),
        sorted(vec![pg.kit.buyer, pg.kit.supplier])
    );
    let stored: i64 = sqlx::query_scalar("SELECT version FROM finance.sales WHERE id = $1")
        .bind(moved_sale)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(of(moved_sale).version, stored);
}

#[sqlx::test(migrations = false)]
async fn the_company_counts_list_its_sale_allocations_ended_ones_included(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(1_000).await;
    let other = pg.sale_contract(1_000).await;
    let sale = pg
        .whole(contract.id(), &[(sacks(10), None)], "pending")
        .await;
    pg.allocation(sale, other.id(), sacks(10), 2, true).await;

    let counts = PgCompanyDataRepository::new(pool.clone())
        .count(pg.company())
        .await
        .unwrap();
    let elsewhere = PgCompanyDataRepository::new(pool.clone())
        .count(Uuid::now_v7())
        .await
        .unwrap();

    assert_eq!(counts.sale_allocations, 2);
    assert_eq!(elsewhere.sale_allocations, 0);
}

async fn offset(pool: &PgPool, company_id: Uuid, contract_id: Uuid, sale_id: Option<Uuid>) {
    sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, contract_id, sale_id, amount, settled_on, created_at)
         VALUES ($1, $2, $3, $4, 100, '2026-03-20', now())",
    )
    .bind(Uuid::now_v7())
    .bind(company_id)
    .bind(contract_id)
    .bind(sale_id)
    .execute(pool)
    .await
    .unwrap();
}

async fn run(pool: &PgPool, sql: &'static str) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut *tx).await?;
    tx.commit().await
}

async fn foreign_key(pool: &PgPool) -> Option<bool> {
    sqlx::query_scalar(
        "SELECT convalidated FROM pg_constraint
         WHERE conrelid = 'finance.offsets'::regclass AND conname = 'offsets_sale_company_fkey'",
    )
    .fetch_optional(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_offset_never_names_a_sale_of_another_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let sale = pg.sale(sacks(10), None, "pending").await;
    offset(&pool, pg.company(), contract.id(), Some(sale)).await;

    let crossed = sqlx::query(
        "INSERT INTO finance.offsets
           (id, company_id, contract_id, sale_id, amount, settled_on, created_at)
         VALUES ($1, $2, $3, $4, 100, '2026-03-20', now())",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .bind(contract.id())
    .bind(sale)
    .execute(&pool)
    .await
    .unwrap_err();

    assert_eq!(foreign_key(&pool).await, Some(true));
    assert_eq!(
        crossed
            .as_database_error()
            .and_then(|error| error.constraint()),
        Some("offsets_sale_company_fkey")
    );
}

#[sqlx::test(migrations = false)]
async fn the_foreign_key_migration_refuses_a_crossed_offset_and_changes_nothing(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let sale = pg.sale(sacks(10), None, "pending").await;
    run(&pool, DOWN).await.unwrap();
    offset(&pool, Uuid::now_v7(), contract.id(), Some(sale)).await;

    let refused = run(&pool, UP).await.unwrap_err().to_string();

    assert!(refused.contains("empresa divergente"), "{refused}");
    assert_eq!(foreign_key(&pool).await, None);
}

#[sqlx::test(migrations = false)]
async fn the_foreign_key_migration_skips_offsets_without_a_sale_and_runs_again(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let sale = pg.sale(sacks(10), None, "pending").await;
    run(&pool, DOWN).await.unwrap();
    sqlx::query("ALTER TABLE finance.offsets ALTER COLUMN sale_id DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    offset(&pool, pg.company(), contract.id(), Some(sale)).await;
    offset(&pool, pg.company(), contract.id(), None).await;

    run(&pool, UP).await.unwrap();
    run(&pool, UP).await.unwrap();

    assert_eq!(foreign_key(&pool).await, Some(true));
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 2);
}
