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
const VALIDATE: &str =
    include_str!("../../../migrations/20261211120100_validate_offsets_sale_company_fkey.up.sql");
const ORIGINS_UP: &str =
    include_str!("../../../migrations/20270108120000_add_sale_allocation_origins.up.sql");
const ORIGINS_DOWN: &str =
    include_str!("../../../migrations/20270108120000_add_sale_allocation_origins.down.sql");
const ORIGINS_VALIDATE: &str =
    include_str!("../../../migrations/20270108120100_validate_sale_allocation_origins.up.sql");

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
                quantity: Some(sacks(count)),
                agreed_value: None,
                pricing,
                premium: None,
                payment_modality: match pricing {
                    Pricing::ToBeFixed => PaymentModality::OnFixation,
                    Pricing::Fixed(_) | Pricing::BoardPrice => PaymentModality::OnDelivery,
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
                    advance_balance: None,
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
         WHERE s.company_id = $1 AND s.contract_id IS NOT NULL
           AND s.status NOT IN ('canceled', 'reverted')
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
async fn a_sale_whose_items_do_not_add_up_to_its_allocations_opens_and_refuses_a_new_split(
    pool: PgPool,
) {
    use crate::application::usecases::sale::reallocation::LineRequest;
    use crate::application::usecases::sale::set_allocations::{
        SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
    };

    let pg = Pg::new(&pool).await;
    let contract = pg
        .contract(ContractKind::Sale, Pricing::Fixed(12_000), 1_000)
        .await;
    let id = pg.sale(sacks(100), None, "pending").await;
    pg.allocation(id, contract.id(), sacks(40), 1, false).await;
    pg.item(id, 1, sacks(50), None, None).await;
    pg.item(id, 2, sacks(50), None, None).await;

    let opened = pg
        .repositories
        .sales
        .find(pg.company(), id)
        .await
        .unwrap()
        .unwrap();
    let listed = pg
        .repositories
        .sales
        .list(
            pg.company(),
            &SaleFilter::default(),
            &shared_kernel::PageRequest::new(None, Some(100)).unwrap(),
        )
        .await
        .unwrap();
    let result = SetSaleAllocationsUseCase::new(
        pg.repositories.clone(),
        pg.kit.ports.clone(),
        pg.kit.fiscal_notes.clone(),
    )
    .handle(
        &pg.kit.owner(),
        SetSaleAllocationsRequest {
            id,
            version: opened.version(),
            allocations: vec![LineRequest {
                contract_id: contract.id(),
                quantity: sacks(30),
            }],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: false,
            correction: None,
        },
    )
    .await
    .map(|response| response.data);

    assert_eq!(opened.items().len(), 2);
    assert_eq!(opened.unallocated_quantity(), sacks(60));
    assert_eq!(listed.items, std::slice::from_ref(&opened));
    assert!(
        matches!(
            result,
            Err(shared_kernel::UseCaseError::Domain(
                shared_kernel::DomainError::Rule {
                    code: "sale_split_mismatch",
                    ..
                }
            ))
        ),
        "{result:?}"
    );
    let after = pg.repositories.sales.find(pg.company(), id).await.unwrap();
    assert_eq!(after, Some(opened));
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
    assert_eq!(totals[&first.id()].delivered, sacks(100));
    let groups = pg
        .repositories
        .contracts
        .aggregate(pg.company(), &ContractFilter::default())
        .await
        .unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].to_move.quantity, sacks(1_000 - 100));
    assert_eq!(groups[0].to_move.unpriced_quantity, sacks(1_000 - 100));
}

#[sqlx::test(migrations = false)]
async fn the_totals_take_the_complete_filter_in_sql_and_never_another_companys_contracts(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let other = pg.another_company();
    let full = pg.sale_contract(100).await;
    pg.whole(full.id(), &[(sacks(100), Some(13_000))], "priced")
        .await;
    let short = pg.sale_contract(100).await;
    pg.whole(short.id(), &[(sacks(40), None)], "pending").await;
    let foreign = other.sale_contract(100).await;
    other
        .whole(foreign.id(), &[(sacks(100), Some(13_000))], "priced")
        .await;
    let aggregate = |complete: Option<bool>| {
        let contracts = pg.repositories.contracts.clone();
        let company = pg.company();
        async move {
            contracts
                .aggregate(
                    company,
                    &ContractFilter {
                        complete,
                        ..ContractFilter::default()
                    },
                )
                .await
                .unwrap()
        }
    };

    let all = aggregate(None).await;
    let complete = aggregate(Some(true)).await;
    let incomplete = aggregate(Some(false)).await;

    assert_eq!(all[0].contracted.quantity, sacks(200));
    assert_eq!(all[0].to_move.quantity, sacks(60));
    assert_eq!(complete.len(), 1);
    assert_eq!(complete[0].contracted.quantity, sacks(100));
    assert_eq!(complete[0].to_move.quantity, 0);
    assert_eq!(incomplete.len(), 1);
    assert_eq!(incomplete[0].contracted.quantity, sacks(100));
    assert_eq!(incomplete[0].to_move.quantity, sacks(60));
}

#[sqlx::test(migrations = false)]
async fn a_split_sale_delivers_each_share_to_its_own_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let seven = pg.sale_contract(1_000).await;
    let eight = pg.sale_contract(1_000).await;
    let gone = pg.sale_contract(1_000).await;
    let ticket = pg.sale(76_500_000, None, "pending").await;
    let to_seven = pg
        .allocation(ticket, seven.id(), 19_219_800, 1, false)
        .await;
    let to_eight = pg
        .allocation(ticket, eight.id(), 57_280_200, 2, false)
        .await;
    pg.allocation(ticket, gone.id(), 19_219_800, 3, true).await;
    pg.item(ticket, 1, 19_219_800, Some(13_000), Some(to_seven))
        .await;
    pg.item(ticket, 2, 57_280_200, None, Some(to_eight)).await;

    let totals = pg
        .repositories
        .contracts
        .totals(pg.company(), &[seven.id(), eight.id(), gone.id()])
        .await
        .unwrap();

    assert_eq!(totals[&seven.id()].delivered, 19_219_800);
    assert_eq!(totals[&seven.id()].priced_quantity, 19_219_800);
    assert_eq!(totals[&seven.id()].unpriced_delivered, 0);
    assert_eq!(totals[&eight.id()].delivered, 57_280_200);
    assert_eq!(totals[&eight.id()].unpriced_delivered, 57_280_200);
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
    pg.whole(over.id(), &[(sacks(40), None)], "priced").await;
    pg.whole(over.id(), &[(sacks(30), None)], "reverted").await;
    let canceled = pg.sale_contract(100).await;
    pg.whole(canceled.id(), &[(sacks(100), None)], "canceled")
        .await;
    pg.whole(canceled.id(), &[(sacks(100), None)], "reverted")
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
                due_on: None,
                version: Some(
                    pg.repositories
                        .sales
                        .find(pg.company(), moved_sale)
                        .await
                        .unwrap()
                        .unwrap()
                        .version(),
                ),
                confirm_end_allocations: Some(true),
                confirm_over_contract: None,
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
    super::testing::revert_after(&pool, "20261211120100").await;
    let sale = pg.sale(sacks(10), None, "pending").await;
    run(&pool, DOWN).await.unwrap();
    sqlx::query("ALTER TABLE finance.offsets ALTER COLUMN sale_id DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    offset(&pool, pg.company(), contract.id(), Some(sale)).await;
    offset(&pool, pg.company(), contract.id(), None).await;

    run(&pool, UP).await.unwrap();
    assert_eq!(foreign_key(&pool).await, Some(false));
    run(&pool, UP).await.unwrap();
    run(&pool, VALIDATE).await.unwrap();

    assert_eq!(foreign_key(&pool).await, Some(true));
    let kept: i64 = sqlx::query_scalar("SELECT count(*) FROM finance.offsets")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(kept, 2);
}

impl Pg {
    fn another_company(&self) -> Self {
        Self {
            pool: self.pool.clone(),
            kit: Kit::new(),
            repositories: self.repositories.clone(),
        }
    }

    async fn page_of(&self, complete: &str, page: u32, per_page: u32) -> ListContractsResponse {
        ListContractsUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                ListContractsRequest {
                    page: Some(page),
                    per_page: Some(per_page),
                    kind: None,
                    partner_id: None,
                    product_id: None,
                    harvest_id: None,
                    payment_modality: None,
                    status: None,
                    number: None,
                    broker_id: None,
                    signed: None,
                    complete: Some(complete.to_string()),
                    advance_balance: None,
                },
            )
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn the_complete_filter_cuts_before_the_page_and_never_counts_another_company(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = pg.another_company();
    for _ in 0..3 {
        let contract = pg.sale_contract(10).await;
        pg.whole(contract.id(), &[(sacks(10), None)], "pending")
            .await;
    }
    let open = pg.sale_contract(10).await;
    pg.whole(open.id(), &[(sacks(9), None)], "pending").await;
    let foreign = other.sale_contract(10).await;
    sqlx::query(
        "INSERT INTO finance.sales
           (id, company_id, movement_id, movement_kind, buyer_id, product_id, quantity,
            sold_on, occurred_at, harvest_id, contract_id, status, created_at)
         VALUES ($1, $2, $3, 'exit', $4, $5, $6, '2026-03-20', now(), $7, $8, 'pending', now())",
    )
    .bind(Uuid::now_v7())
    .bind(other.company())
    .bind(Uuid::now_v7())
    .bind(other.kit.buyer)
    .bind(other.kit.soybean.id)
    .bind(sacks(10))
    .bind(other.kit.harvest.id)
    .bind(foreign.id())
    .execute(&pool)
    .await
    .unwrap();

    let first = pg.page_of("true", 1, 2).await;
    let second = pg.page_of("true", 2, 2).await;
    let incomplete = pg.page_of("false", 1, 10).await;

    assert_eq!(first.meta.total, 3);
    assert_eq!(first.data.len(), 2);
    assert_eq!(second.meta.total, 3);
    assert_eq!(second.data.len(), 1);
    assert!(first.data.iter().all(|view| view.figures.complete));
    assert_eq!(incomplete.meta.total, 1);
    assert_eq!(incomplete.data[0].contract.id(), open.id());
    let totals = pg
        .repositories
        .contracts
        .totals(pg.company(), &[foreign.id()])
        .await
        .unwrap();
    assert!(totals.is_empty());
    assert!(
        !pg.repositories
            .contracts
            .in_use(pg.company(), foreign.id())
            .await
            .unwrap()
    );
    assert!(
        pg.repositories
            .contracts
            .sale_buyers(pg.company(), foreign.id())
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_contract_is_complete_at_its_quantity_and_over_delivered_only_above_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let below = pg.sale_contract(100).await;
    pg.whole(below.id(), &[(sacks(99), None)], "pending").await;
    let exact = pg.sale_contract(100).await;
    pg.whole(exact.id(), &[(sacks(100), None)], "pending").await;
    let above = pg.sale_contract(100).await;
    pg.whole(above.id(), &[(sacks(101), None)], "pending").await;
    let empty = pg.sale_contract(100).await;

    let all = pg.list(None).await;

    let flags = |id: Uuid| {
        let view = all
            .data
            .iter()
            .find(|view| view.contract.id() == id)
            .unwrap();
        (view.figures.complete, view.figures.over_delivered)
    };
    assert_eq!(flags(empty.id()), (false, false));
    assert_eq!(flags(below.id()), (false, false));
    assert_eq!(flags(exact.id()), (true, false));
    assert_eq!(flags(above.id()), (true, true));
}

#[sqlx::test(migrations = false)]
async fn a_canceled_sale_or_an_ended_allocation_does_not_use_the_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    pg.whole(contract.id(), &[(sacks(10), None)], "canceled")
        .await;
    let moved = pg.sale(sacks(10), None, "pending").await;
    pg.allocation(moved, contract.id(), sacks(10), 1, true)
        .await;
    pg.item(moved, 1, sacks(10), None, None).await;

    let contracts = &pg.repositories.contracts;
    let sales = &pg.repositories.sales;

    assert!(!contracts.in_use(pg.company(), contract.id()).await.unwrap());
    assert!(
        contracts
            .sale_buyers(pg.company(), contract.id())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        sales
            .of_contract(pg.company(), contract.id())
            .await
            .unwrap()
            .iter()
            .all(|sale| sale.id() != moved)
    );
    assert!(
        sales
            .awaiting_fixation(pg.company(), contract.id())
            .await
            .unwrap()
            .is_empty()
    );
    let listed = sales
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
    assert_eq!(
        contracts
            .totals(pg.company(), &[contract.id()])
            .await
            .unwrap()
            .get(&contract.id())
            .map_or(0, |totals| totals.delivered),
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_transfer_waits_for_a_board_price_only_while_it_has_no_active_allocation(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let free = pg.sale(sacks(10), None, "pending").await;
    pg.item(free, 1, sacks(10), None, None).await;
    let ended = pg.sale(sacks(10), None, "pending").await;
    pg.allocation(ended, contract.id(), sacks(10), 1, true)
        .await;
    pg.item(ended, 1, sacks(10), None, None).await;
    let taken = pg.sale(sacks(10), None, "pending").await;
    let share = pg
        .allocation(taken, contract.id(), sacks(10), 1, false)
        .await;
    pg.item(taken, 1, sacks(10), None, Some(share)).await;
    sqlx::query("UPDATE finance.sales SET movement_kind = 'transfer' WHERE company_id = $1")
        .bind(pg.company())
        .execute(&pool)
        .await
        .unwrap();

    let waiting = pg
        .repositories
        .sales
        .awaiting_board_price(
            pg.company(),
            pg.kit.soybean.id,
            "2000-01-01T00:00:00Z".parse().unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        sorted(waiting.iter().map(|sale| sale.id()).collect()),
        sorted(vec![free, ended])
    );
}

#[sqlx::test(migrations = false)]
async fn find_sales_lists_the_sale_title_and_each_active_allocation_title_in_position_order(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let category = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $2, 'Vendas', 'income', now())",
    )
    .bind(category)
    .bind(pg.company())
    .execute(&pool)
    .await
    .unwrap();
    let first = pg.sale_contract(1_000).await;
    let second = pg.sale_contract(1_000).await;
    let gone = pg.sale_contract(1_000).await;
    let split = pg.sale(sacks(100), None, "pending").await;
    let to_second = pg.allocation(split, second.id(), sacks(60), 2, false).await;
    let to_first = pg.allocation(split, first.id(), sacks(40), 1, false).await;
    let ended = pg.allocation(split, gone.id(), sacks(5), 3, true).await;
    pg.item(split, 1, sacks(40), None, Some(to_first)).await;
    pg.item(split, 2, sacks(60), None, Some(to_second)).await;
    let whole = pg
        .whole(first.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    for (origin, origin_id, due_on, amount) in [
        ("sale_allocation", to_second, "2026-05-10", 200),
        ("sale_allocation", to_first, "2026-04-10", 100),
        ("sale_allocation", ended, "2026-03-10", 999),
        ("sale", whole, "2026-06-10", 300),
    ] {
        let title = Uuid::now_v7();
        sqlx::query(
            "INSERT INTO finance.titles
               (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
                created_at)
             VALUES ($1, $2, 'receivable', $3, 'Venda', $4, $5, $6, now())",
        )
        .bind(title)
        .bind(pg.company())
        .bind(pg.kit.buyer)
        .bind(category)
        .bind(origin)
        .bind(origin_id)
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
             VALUES ($1, $2, 1, $3::date, $4, 0)",
        )
        .bind(title)
        .bind(pg.company())
        .bind(due_on)
        .bind(amount)
        .execute(&pool)
        .await
        .unwrap();
    }

    let summaries = find_sales(&pool, pg.company(), &[split, whole])
        .await
        .unwrap();

    let amounts = |id: Uuid| -> Vec<i64> {
        summaries
            .iter()
            .find(|summary| summary.id == id)
            .unwrap()
            .installments
            .iter()
            .map(|installment| installment.amount)
            .collect()
    };
    assert_eq!(amounts(split), vec![100, 200]);
    assert_eq!(amounts(whole), vec![300]);
    let foreign = find_sales(&pool, Uuid::now_v7(), &[split, whole])
        .await
        .unwrap();
    assert!(foreign.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_export_lists_every_allocation_of_the_company_ended_ones_in_portuguese(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let other = pg.another_company();
    let contract = pg.sale_contract(100).await;
    let sale = pg.sale(sacks(10), None, "pending").await;
    let live = pg.allocation(sale, contract.id(), sacks(4), 1, false).await;
    let replaced = pg.allocation(sale, contract.id(), sacks(3), 2, true).await;
    let corrected = pg.allocation(sale, contract.id(), sacks(2), 3, true).await;
    sqlx::query(
        "UPDATE finance.sale_allocations SET end_reason = 'corrected', correction_note = 'Peso'
         WHERE id = $1",
    )
    .bind(corrected)
    .execute(&pool)
    .await
    .unwrap();
    let foreign_contract = other.sale_contract(100).await;
    let foreign_sale = other.sale(sacks(10), None, "pending").await;
    sqlx::query(
        "INSERT INTO finance.sale_allocations
           (id, company_id, sale_id, contract_id, quantity, position, created_at)
         VALUES ($1, $2, $3, $4, 1000, 1, now())",
    )
    .bind(Uuid::now_v7())
    .bind(other.company())
    .bind(foreign_sale)
    .bind(foreign_contract.id())
    .execute(&pool)
    .await
    .unwrap();

    let files = super::export::export_company(&pool, pg.company())
        .await
        .unwrap();

    let entry = files
        .iter()
        .find(|entry| entry.path() == "financeiro/alocacoes_das_vendas.csv")
        .unwrap();
    let text = std::str::from_utf8(entry.bytes()).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    for id in [live, replaced, corrected] {
        assert!(lines.iter().any(|line| line.starts_with(&id.to_string())));
    }
    assert!(!text.contains(&foreign_sale.to_string()));
    let line_of = |id: Uuid| {
        lines
            .iter()
            .find(|line| line.starts_with(&id.to_string()))
            .unwrap()
    };
    assert!(line_of(replaced).contains("Substituída"));
    assert!(line_of(corrected).contains("Corrigida;Peso"));
    assert!(!line_of(live).contains("Substituída"));
}

mod purge {
    use super::Kit;
    use crate::application::usecases::company::purge::{
        PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
    };
    use crate::application::usecases::fixtures::inbox;
    use crate::enterprise::value_objects::contract_kind::ContractKind;
    use crate::enterprise::value_objects::payment_modality::PaymentModality;
    use crate::enterprise::value_objects::pricing::Pricing;

    #[tokio::test]
    async fn counts_the_sale_allocations_of_the_company_in_the_result_and_the_audit() {
        let kit = Kit::new();
        let other = Kit::new();
        for (kit, sales) in [(&kit, 2), (&other, 1)] {
            for _ in 0..sales {
                let contract = kit.contract(
                    ContractKind::Sale,
                    100,
                    Pricing::Fixed(6_500),
                    PaymentModality::OnDelivery,
                    None,
                    None,
                );
                let mut sale = kit.sale(kit.buyer, 10, "2026-03-10T15:00:00Z");
                sale.price_by_fixed_contract(contract.id(), 6_500, None)
                    .unwrap();
                kit.store_sale(&sale);
            }
        }

        let counts = PurgeCompanyFinanceUseCase::new(
            kit.store.clone(),
            kit.store.clone(),
            kit.storage.clone(),
        )
        .handle(
            &kit.system(),
            PurgeCompanyFinanceRequest {
                inbox: inbox("finance.CompanyPurged"),
            },
        )
        .await
        .unwrap()
        .data
        .unwrap();

        assert_eq!(counts.sale_allocations, 2);
        assert_eq!(
            kit.store.state().actions[0].after.as_ref().unwrap()["sale_allocations"],
            2
        );
        assert_eq!(other.store.state().sales.len(), 1);
    }
}

async fn sale_title(pg: &Pg, origin: &str, origin_id: Uuid) -> Uuid {
    let category = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.categories (id, company_id, name, kind, created_at)
         VALUES ($1, $2, $3, 'income', now())",
    )
    .bind(category)
    .bind(pg.company())
    .bind(format!("Vendas {category}"))
    .execute(&pg.pool)
    .await
    .unwrap();
    let title = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, partner_id, description, category_id, origin, origin_id,
            created_at)
         VALUES ($1, $2, 'receivable', $3, 'Venda', $4, $5, $6, now())",
    )
    .bind(title)
    .bind(pg.company())
    .bind(pg.kit.buyer)
    .bind(category)
    .bind(origin)
    .bind(origin_id)
    .execute(&pg.pool)
    .await
    .unwrap();
    title
}

async fn sale_note(pg: &Pg, company_id: Uuid, sale_id: Uuid, status: &str) -> Uuid {
    let invoice = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO finance.fiscal_notes
           (invoice_id, company_id, direction, status, operation, operation_id, source_version,
            updated_at)
         VALUES ($1, $2, 'issued', $3, 'sale', $4, 1, now())",
    )
    .bind(invoice)
    .bind(company_id)
    .bind(status)
    .bind(sale_id)
    .execute(&pg.pool)
    .await
    .unwrap();
    invoice
}

async fn missing_invoice(pg: &Pg, title_id: Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM finance.titles_missing_invoice
                        WHERE company_id = $1 AND title_id = $2)",
    )
    .bind(pg.company())
    .bind(title_id)
    .fetch_one(&pg.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn an_allocation_receivable_has_its_nota_fiscal_when_its_sale_has_a_live_note(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(1_000).await;
    let invoiced = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let plain = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let foreign = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let allocation_of = |sale: Uuid| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM finance.sale_allocations WHERE sale_id = $1",
            )
            .bind(sale)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let covered = sale_title(&pg, "sale_allocation", allocation_of(invoiced).await).await;
    let uncovered = sale_title(&pg, "sale_allocation", allocation_of(plain).await).await;
    let other_company = sale_title(&pg, "sale_allocation", allocation_of(foreign).await).await;
    let note = sale_note(&pg, pg.company(), invoiced, "active").await;
    sale_note(&pg, Uuid::now_v7(), foreign, "active").await;

    assert!(!missing_invoice(&pg, covered).await);
    assert!(missing_invoice(&pg, uncovered).await);
    assert!(missing_invoice(&pg, other_company).await);
    let notes = pg
        .repositories
        .documents
        .title_fiscal_notes(pg.company(), covered)
        .await
        .unwrap();
    assert_eq!(notes, vec![(note, None)]);

    sqlx::query("UPDATE finance.fiscal_notes SET status = 'inactive' WHERE invoice_id = $1")
        .bind(note)
        .execute(&pool)
        .await
        .unwrap();
    assert!(missing_invoice(&pg, covered).await);
}

#[sqlx::test(migrations = false)]
async fn the_receivable_of_a_share_is_read_with_its_sale_its_status_and_the_sale_filter(
    pool: PgPool,
) {
    use crate::application::repositories::traits::title_repository::TitleFilter;
    use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(1_000).await;
    let sale = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM finance.sale_allocations WHERE sale_id = $1")
            .bind(sale)
            .fetch_one(&pool)
            .await
            .unwrap();
    let title = sale_title(&pg, "sale_allocation", allocation).await;
    sqlx::query(
        "INSERT INTO finance.installments (title_id, company_id, number, due_on, amount, settled)
         VALUES ($1, $2, 1, '2026-03-20', 130000, 0)",
    )
    .bind(title)
    .bind(pg.company())
    .execute(&pool)
    .await
    .unwrap();
    let origin = TitleOrigin::SaleAllocation(allocation);
    let titles = &pg.repositories.titles;

    let statuses = titles
        .origin_statuses(pg.company(), &[origin])
        .await
        .unwrap();
    let listed = titles
        .list(
            pg.company(),
            &TitleFilter {
                origin: Some(TitleOriginKind::Sale),
                ..Default::default()
            },
            date("2026-03-20"),
            &PageRequest::new(Some(1), Some(20)).unwrap(),
        )
        .await
        .unwrap();
    let sales = pg
        .repositories
        .sales
        .sales_of_allocations(pg.company(), &[allocation, Uuid::now_v7()])
        .await
        .unwrap();
    let foreign = pg
        .repositories
        .sales
        .sales_of_allocations(Uuid::now_v7(), &[allocation])
        .await
        .unwrap();

    assert_eq!(
        statuses.get(&allocation).map(String::as_str),
        Some("priced")
    );
    assert_eq!(listed.items.len(), 1);
    assert_eq!(listed.items[0].id(), title);
    assert_eq!(listed.items[0].origin(), origin);
    assert_eq!(sales, std::collections::HashMap::from([(allocation, sale)]));
    assert!(foreign.is_empty());
}

#[sqlx::test(migrations = false)]
async fn a_sale_priced_by_a_fixed_contract_stores_the_receivable_and_commission_origin_of_its_allocation(
    pool: PgPool,
) {
    use crate::enterprise::value_objects::title_origin::TitleOrigin;

    let pg = Pg::new(&pool).await;
    let contract = pg
        .contract(ContractKind::Sale, Pricing::Fixed(13_000), 1_000)
        .await;
    let free = pg.sale(sacks(10), None, "pending").await;
    pg.item(free, 1, sacks(10), None, None).await;

    let sale = UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSaleRequest {
                id: free,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data;

    let allocation_id = sale.whole_allocation_id().unwrap();
    let titles = pg
        .repositories
        .titles
        .by_origins(pg.company(), &[TitleOrigin::SaleAllocation(allocation_id)])
        .await
        .unwrap();
    assert_eq!(titles.len(), 1);
    assert_eq!(titles[0].amount(), 130_000);
    let by_movement = crate::infra::database::queries::find_sale_titles_by_movement(
        &pool,
        pg.company(),
        &[sale.movement_id()],
    )
    .await
    .unwrap();
    assert_eq!(
        by_movement,
        std::collections::HashMap::from([(sale.movement_id(), titles[0].id())])
    );
    let old_origin: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles WHERE origin = 'sale' AND origin_id = $1",
    )
    .bind(free)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(old_origin, 0);
    let statuses = pg
        .repositories
        .titles
        .origin_statuses(pg.company(), &[TitleOrigin::SaleAllocation(allocation_id)])
        .await
        .unwrap();
    assert_eq!(
        statuses.get(&allocation_id).map(String::as_str),
        Some("priced")
    );
    let sales = pg
        .repositories
        .sales
        .sales_of_allocations(pg.company(), &[allocation_id, Uuid::now_v7()])
        .await
        .unwrap();
    assert_eq!(
        sales,
        std::collections::HashMap::from([(allocation_id, free)])
    );
    let foreign = pg
        .repositories
        .sales
        .sales_of_allocations(Uuid::now_v7(), &[allocation_id])
        .await
        .unwrap();
    assert!(foreign.is_empty());
    let listed = pg
        .repositories
        .titles
        .list(
            pg.company(),
            &crate::application::repositories::traits::title_repository::TitleFilter {
                origin: Some(crate::enterprise::value_objects::title_origin::TitleOriginKind::Sale),
                ..Default::default()
            },
            date("2026-03-20"),
            &PageRequest::new(Some(1), Some(20)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(listed.items.len(), 1);
    assert_eq!(listed.items[0].id(), titles[0].id());
    let commission_origin: Option<String> = sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = 'finance.commissions'::regclass AND conname = 'commissions_origin_check'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(commission_origin.unwrap().contains("sale_allocation"));
}

async fn check_of(pool: &PgPool, table: &str, name: &str) -> String {
    sqlx::query_scalar(
        "SELECT pg_get_constraintdef(oid) FROM pg_constraint
         WHERE conrelid = $1::regclass AND conname = $2",
    )
    .bind(table)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_origin_migration_runs_again_and_reverts_only_without_allocation_titles(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let sale = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM finance.sale_allocations WHERE sale_id = $1")
            .bind(sale)
            .fetch_one(&pool)
            .await
            .unwrap();

    run(&pool, ORIGINS_UP).await.unwrap();
    run(&pool, ORIGINS_VALIDATE).await.unwrap();
    let title = sale_title(&pg, "sale_allocation", allocation).await;
    let refused = run(&pool, ORIGINS_DOWN).await.unwrap_err().to_string();
    assert!(refused.contains("does not go back"), "{refused}");
    assert!(
        check_of(&pool, "finance.commissions", "commissions_origin_check")
            .await
            .contains("sale_allocation")
    );

    sqlx::query("DELETE FROM finance.titles WHERE id = $1")
        .bind(title)
        .execute(&pool)
        .await
        .unwrap();
    run(&pool, ORIGINS_DOWN).await.unwrap();

    let titles = check_of(&pool, "finance.titles", "titles_origin_check").await;
    assert!(!titles.contains("sale_allocation"), "{titles}");
    assert!(titles.contains("contract_shortfall"), "{titles}");
    assert!(
        !check_of(&pool, "finance.commissions", "commissions_origin_check")
            .await
            .contains("sale_allocation")
    );
    run(&pool, ORIGINS_UP).await.unwrap();
    run(&pool, ORIGINS_VALIDATE).await.unwrap();
    assert!(
        check_of(&pool, "finance.titles", "titles_origin_check")
            .await
            .contains("sale_allocation")
    );
}

#[sqlx::test(migrations = false)]
async fn find_sales_gives_a_share_priced_by_fixations_only_its_fixation_installments(pool: PgPool) {
    use crate::application::usecases::fixation::register::{
        RegisterFixationRequest, RegisterFixationUseCase,
    };

    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(1_000).await;
    RegisterFixationUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            RegisterFixationRequest {
                contract_id: contract.id(),
                quantity: sacks(600),
                price_per_sack: 13_000,
                fixed_on: date("2026-03-10"),
                retry: None,
            },
        )
        .await
        .unwrap();
    let free = pg.sale(sacks(10), None, "pending").await;
    pg.item(free, 1, sacks(10), None, None).await;

    let sale = UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSaleRequest {
                id: free,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data;

    assert!(sale.is_priced_by_fixations());
    let allocation_id = sale.whole_allocation_id().unwrap();
    let own: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles
         WHERE (origin = 'sale' AND origin_id = $1) OR (origin = 'sale_allocation' AND origin_id = $2)",
    )
    .bind(free)
    .bind(allocation_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(own, 0);
    let summaries = find_sales(&pool, pg.company(), &[free]).await.unwrap();
    let amounts: Vec<i64> = summaries[0]
        .installments
        .iter()
        .map(|installment| installment.amount)
        .collect();
    assert_eq!(amounts, vec![130_000]);
}

async fn check_validated(pool: &PgPool, table: &str, name: &str) -> bool {
    sqlx::query_scalar(
        "SELECT convalidated FROM pg_constraint WHERE conrelid = $1::regclass AND conname = $2",
    )
    .bind(table)
    .bind(name)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn digest(pool: &PgPool, table: &'static str, filter: &'static str) -> String {
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT coalesce(md5(string_agg(t::text, '|' ORDER BY t.id)), '') FROM finance.{table} t {filter}"
    )))
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_origin_migration_changes_no_row_and_takes_allocation_rows_before_it_is_validated(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.sale_contract(100).await;
    let sale = pg
        .whole(contract.id(), &[(sacks(10), Some(13_000))], "priced")
        .await;
    let allocation: Uuid =
        sqlx::query_scalar("SELECT id FROM finance.sale_allocations WHERE sale_id = $1")
            .bind(sale)
            .fetch_one(&pool)
            .await
            .unwrap();
    sale_title(&pg, "sale", sale).await;
    run(&pool, ORIGINS_DOWN).await.unwrap();
    let titles_before = digest(&pool, "titles", "").await;
    let sales_before = digest(&pool, "sales", "").await;
    let allocations_before = digest(&pool, "sale_allocations", "").await;

    run(&pool, ORIGINS_UP).await.unwrap();

    assert_eq!(digest(&pool, "titles", "").await, titles_before);
    assert_eq!(digest(&pool, "sales", "").await, sales_before);
    assert_eq!(
        digest(&pool, "sale_allocations", "").await,
        allocations_before
    );
    assert!(!check_validated(&pool, "finance.titles", "titles_origin_check").await);
    assert!(!check_validated(&pool, "finance.commissions", "commissions_origin_check").await);
    sale_title(&pg, "sale_allocation", allocation).await;
    run(&pool, ORIGINS_VALIDATE).await.unwrap();
    assert!(check_validated(&pool, "finance.titles", "titles_origin_check").await);
    assert!(check_validated(&pool, "finance.commissions", "commissions_origin_check").await);
    let legacy: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.titles WHERE origin = 'sale' AND origin_id = $1",
    )
    .bind(sale)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(legacy, 1);
    let rogue = sqlx::query(
        "INSERT INTO finance.titles
           (id, company_id, kind, description, category_id, origin, origin_id, created_at)
         SELECT $1, company_id, 'receivable', 'x', category_id, 'rogue', $2, now()
         FROM finance.titles LIMIT 1",
    )
    .bind(Uuid::now_v7())
    .bind(Uuid::now_v7())
    .execute(&pool)
    .await;
    assert!(rogue.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_origin_migration_refuses_a_check_in_an_unknown_shape_and_changes_nothing(
    pool: PgPool,
) {
    Pg::new(&pool).await;
    run(&pool, ORIGINS_DOWN).await.unwrap();
    for (table, name, other_table, other) in [
        (
            "finance.titles",
            "titles_origin_check",
            "finance.commissions",
            "commissions_origin_check",
        ),
        (
            "finance.commissions",
            "commissions_origin_check",
            "finance.titles",
            "titles_origin_check",
        ),
    ] {
        let known = check_of(&pool, table, name).await;
        let recreate = |definition: String| {
            let pool = pool.clone();
            async move {
                sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
                    "ALTER TABLE {table} DROP CONSTRAINT {name};
                     ALTER TABLE {table} ADD CONSTRAINT {name} {definition}"
                )))
                .execute(&pool)
                .await
                .unwrap();
            }
        };
        recreate("CHECK (origin IN ('sale', 'gift'))".to_string()).await;

        let refused = run(&pool, ORIGINS_UP).await.unwrap_err().to_string();

        assert!(
            refused.contains(&format!("{name} is not in a known shape")),
            "{refused}"
        );
        assert!(
            !check_of(&pool, other_table, other)
                .await
                .contains("sale_allocation")
        );
        recreate(known).await;
    }
    run(&pool, ORIGINS_UP).await.unwrap();
    run(&pool, ORIGINS_VALIDATE).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_brokered_allocation_earns_its_commission_and_cancel_keeps_the_canceled_part_visible(
    pool: PgPool,
) {
    use crate::application::repositories::traits::unit_of_work::Changes as UowChanges;
    use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
    use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
    use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;

    let pg = Pg::new(&pool).await;
    let contract = pg
        .contract(ContractKind::Sale, Pricing::ToBeFixed, 1_000)
        .await;
    let brokerage = Brokerage::new(
        pg.company(),
        contract.id(),
        BrokerageTerms {
            broker_id: pg.kit.broker,
            rate: CommissionRate::PerSack(10),
            due_on: None,
            on_net: false,
        },
    );
    let mut changes = UowChanges::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "brokerage",
        brokerage.id(),
    ));
    changes.brokerages.push(Stored::New(brokerage));
    assert!(pg.repositories.unit_of_work.commit(changes).await.unwrap());
    let free = pg.sale(sacks(10), None, "pending").await;
    pg.item(free, 1, sacks(10), None, None).await;
    let sale = UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.kit.owner(),
            UpdateSaleRequest {
                id: free,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data;
    let allocation_id = sale.whole_allocation_id().unwrap();
    let origins = [
        CommissionOrigin::SaleAllocation(allocation_id),
        CommissionOrigin::Sale(free),
    ];

    let earned = pg
        .repositories
        .commissions
        .of_deliveries(pg.company(), &origins)
        .await
        .unwrap();
    let foreign = pg
        .repositories
        .commissions
        .of_deliveries(Uuid::now_v7(), &origins)
        .await
        .unwrap();

    assert_eq!(earned.len(), 1);
    assert_eq!(
        earned[0].origin(),
        CommissionOrigin::SaleAllocation(allocation_id)
    );
    assert_eq!(earned[0].value(), Some(100));
    assert!(foreign.is_empty());
    let legacy_rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM finance.commissions WHERE origin = 'sale' AND origin_id = $1",
    )
    .bind(free)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(legacy_rows, 0);

    CancelSaleUseCase::new(pg.repositories.clone())
        .handle(
            &pg.kit.member(&["sale:update"]),
            CancelSaleRequest { id: free },
        )
        .await
        .unwrap();

    let after = pg
        .repositories
        .commissions
        .of_deliveries(pg.company(), &origins)
        .await
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].status().as_str(), "reversed");
    assert_eq!(
        after[0].origin(),
        CommissionOrigin::SaleAllocation(allocation_id)
    );
}
