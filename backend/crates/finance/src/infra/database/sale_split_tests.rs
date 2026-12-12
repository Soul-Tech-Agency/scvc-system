use shared_kernel::events::ActionPerformed;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller, PageRequest};
use sqlx::PgPool;
use uuid::Uuid;

use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::fixtures::{Kit, date, moment, sacks};
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

struct Pg {
    pool: PgPool,
    kit: Kit,
    owner: Actor,
    repositories: Repositories,
}

impl Pg {
    async fn new(pool: &PgPool) -> Self {
        migrate(pool).await;
        let kit = Kit::new();
        Self {
            pool: pool.clone(),
            owner: kit.owner(),
            kit,
            repositories: pg_repositories(pool),
        }
    }

    async fn save(&self, id: Uuid, fill: impl FnOnce(&mut Changes)) {
        let mut changes = Changes::audited(ActionPerformed::new(
            &Caller::system(None),
            "finance.test",
            "test",
            id,
        ));
        fill(&mut changes);
        assert!(
            self.repositories
                .unit_of_work
                .commit(changes)
                .await
                .unwrap()
        );
    }

    async fn contract(&self, pricing: Pricing) -> Contract {
        let contract = Contract::new(
            self.kit.company_id,
            ContractTerms {
                kind: ContractKind::Sale,
                partner_id: self.kit.buyer,
                product_id: self.kit.soybean.id,
                harvest_id: self.kit.harvest.id,
                quantity: sacks(1_000),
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
        self.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(contract.clone()))
        })
        .await;
        contract
    }

    async fn sale(&self, quantity: i64) -> Sale {
        let sale = Sale::new(SaleDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(self.kit.buyer),
            product_id: self.kit.soybean.id,
            quantity,
            occurred_at: moment("2026-03-20T15:00:00Z"),
            harvest_id: Some(self.kit.harvest.id),
        })
        .unwrap();
        self.save(sale.id(), |changes| {
            changes.sales.push(Stored::New(sale.clone()))
        })
        .await;
        sale
    }

    async fn split(&self, sale: &Sale, lines: &[(&Contract, i64)]) -> Sale {
        SetSaleAllocationsUseCase::new(self.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.owner,
                SetSaleAllocationsRequest {
                    id: sale.id(),
                    version: sale.version(),
                    allocations: lines
                        .iter()
                        .map(|(contract, quantity)| LineRequest {
                            contract_id: contract.id(),
                            quantity: *quantity,
                        })
                        .collect(),
                    remainder_price_per_sack: None,
                    confirm_over_contract: false,
                },
            )
            .await
            .unwrap()
            .data
    }

    async fn items(&self, sale_id: Uuid) -> Vec<(Option<Uuid>, i64, bool)> {
        sqlx::query_as(
            "SELECT allocation_id, quantity, price_per_sack IS NOT NULL
             FROM finance.sale_items WHERE sale_id = $1 ORDER BY line",
        )
        .bind(sale_id)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    async fn listed(&self, unallocated: bool) -> Vec<Uuid> {
        self.repositories
            .sales
            .list(
                self.kit.company_id,
                &SaleFilter {
                    unallocated: Some(unallocated),
                    ..SaleFilter::default()
                },
                &PageRequest::new(None, Some(100)).unwrap(),
            )
            .await
            .unwrap()
            .items
            .iter()
            .map(Sale::id)
            .collect()
    }
}

#[sqlx::test(migrations = false)]
async fn a_split_writes_each_shares_items_and_the_contract_totals_match_the_sale(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let fixed = pg.contract(Pricing::Fixed(12_000)).await;
    let to_be_fixed = pg.contract(Pricing::ToBeFixed).await;
    let fixation = Fixation::new(
        pg.kit.company_id,
        to_be_fixed.id(),
        sacks(30),
        13_000,
        date("2026-03-10"),
    )
    .unwrap();
    pg.save(fixation.id(), |changes| {
        changes.fixations.push(fixation.clone())
    })
    .await;
    let sale = pg.sale(sacks(100)).await;

    let saved = pg
        .split(&sale, &[(&fixed, sacks(40)), (&to_be_fixed, sacks(50))])
        .await;

    let fixed_share = saved.allocation_of(fixed.id()).unwrap().id();
    let waiting_share = saved.allocation_of(to_be_fixed.id()).unwrap().id();
    let mut items = pg.items(sale.id()).await;
    items.sort();
    let mut expected = vec![
        (None, sacks(10), false),
        (Some(fixed_share), sacks(40), true),
        (Some(waiting_share), sacks(30), true),
        (Some(waiting_share), sacks(20), false),
    ];
    expected.sort();
    assert_eq!(items, expected);
    let loaded = pg
        .repositories
        .sales
        .find(pg.kit.company_id, sale.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded, saved);
    let totals = pg
        .repositories
        .contracts
        .totals(pg.kit.company_id, &[fixed.id(), to_be_fixed.id()])
        .await
        .unwrap();
    assert_eq!(totals[&fixed.id()].delivered, sacks(40));
    assert_eq!(totals[&fixed.id()].unpriced_delivered, 0);
    assert_eq!(totals[&to_be_fixed.id()].delivered, sacks(50));
    let unpriced_share: i64 = loaded
        .allocation_items(waiting_share)
        .filter(|item| !item.is_priced())
        .map(|item| item.quantity())
        .sum();
    assert_eq!(totals[&to_be_fixed.id()].unpriced_delivered, unpriced_share);
    assert_eq!(unpriced_share, sacks(20));
    let receivables = pg
        .repositories
        .titles
        .by_origins(
            pg.kit.company_id,
            &[
                TitleOrigin::SaleAllocation(fixed_share),
                TitleOrigin::Fixation(fixation.id()),
            ],
        )
        .await
        .unwrap();
    assert_eq!(receivables.len(), 2);
}

#[sqlx::test(migrations = false)]
async fn moving_quantity_ends_the_changed_share_and_keeps_the_unchanged_one(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract(Pricing::Fixed(12_000)).await;
    let second = pg.contract(Pricing::Fixed(12_500)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg
        .split(&sale, &[(&first, sacks(40)), (&second, sacks(60))])
        .await;
    let kept = saved.allocation_of(first.id()).unwrap().id();
    let old = saved.allocation_of(second.id()).unwrap().id();

    let moved = pg
        .split(&saved, &[(&second, sacks(50)), (&first, sacks(40))])
        .await;

    assert_eq!(moved.allocation_of(first.id()).unwrap().id(), kept);
    assert_eq!(moved.allocation_of(first.id()).unwrap().position(), 2);
    assert_ne!(moved.allocation_of(second.id()).unwrap().id(), old);
    let ended: Option<String> =
        sqlx::query_scalar("SELECT end_reason FROM finance.sale_allocations WHERE id = $1")
            .bind(old)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("replaced"));
    let live = pg
        .repositories
        .titles
        .by_origins(
            pg.kit.company_id,
            &[
                TitleOrigin::SaleAllocation(old),
                TitleOrigin::SaleAllocation(kept),
            ],
        )
        .await
        .unwrap();
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].origin(), TitleOrigin::SaleAllocation(kept));
}

#[sqlx::test(migrations = false)]
async fn the_unallocated_filter_runs_in_sql_and_leaves_canceled_sales_out(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let partial = pg.sale(sacks(100)).await;
    pg.split(&partial, &[(&contract, sacks(40))]).await;
    let whole = pg.sale(sacks(100)).await;
    pg.split(&whole, &[(&contract, sacks(100))]).await;
    let mut canceled = pg.sale(sacks(100)).await;
    canceled.cancel().unwrap();
    pg.save(canceled.id(), |changes| {
        changes.sales.push(Stored::Changed(canceled.clone()))
    })
    .await;

    assert_eq!(pg.listed(true).await, [partial.id()]);
    let mut others = pg.listed(false).await;
    others.sort();
    let mut expected = vec![whole.id(), canceled.id()];
    expected.sort();
    assert_eq!(others, expected);
}

#[sqlx::test(migrations = false)]
async fn a_whole_share_whose_items_were_saved_without_it_reads_them_as_its_own(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&contract, sacks(100))]).await;
    let share = saved.allocation_of(contract.id()).unwrap().id();
    sqlx::query("UPDATE finance.sale_items SET allocation_id = NULL WHERE sale_id = $1")
        .bind(sale.id())
        .execute(&pool)
        .await
        .unwrap();

    let loaded = pg
        .repositories
        .sales
        .find(pg.kit.company_id, sale.id())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(loaded.allocation_items(share).count(), 1);
    assert_eq!(loaded.remainder_items().count(), 0);
}
