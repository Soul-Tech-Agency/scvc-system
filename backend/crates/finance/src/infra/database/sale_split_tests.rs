use chrono::{DateTime, Utc};
use shared_kernel::events::{ActionPerformed, BalanceChange, MovementRegistered};
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, Caller, DomainError, PageRequest, RepositoryError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::commission_reversal_tests::rows;
use super::legacy_link::{LegacyLinking, legacy_link_report, link_legacy_money};
use super::queries::claim_sale_version;
use super::repositories as pg_repositories;
use super::testing::migrate;
use crate::application::repositories::traits::sale_repository::SaleFilter;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::Repositories;
use crate::application::usecases::commercial::undo_sale;
use crate::application::usecases::fixtures::{
    Kit, date, inbox, moment, sacks, system, unique_name,
};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::movement::apply::{
    ApplyMovementRequest, ApplyMovementUseCase, MovementOutcome,
};
use crate::application::usecases::payment_load::PaidLoad;
use crate::application::usecases::reversal::{asked_by, retire_undone};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::application::usecases::settlement::remove::{
    RemoveSettlementRequest, RemoveSettlementUseCase,
};
use crate::enterprise::entities::brokerage::{Brokerage, BrokerageTerms};
use crate::enterprise::entities::contract::{Contract, ContractTerms};
use crate::enterprise::entities::fixation::Fixation;
use crate::enterprise::entities::sale::{Sale, SaleDraft};
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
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
                quantity: Some(sacks(1_000)),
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
        self.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(contract.clone()))
        })
        .await;
        contract
    }

    async fn sale(&self, quantity: i64) -> Sale {
        self.sale_at(quantity, moment("2026-03-20T15:00:00Z")).await
    }

    async fn sale_at(&self, quantity: i64, occurred_at: DateTime<Utc>) -> Sale {
        self.sale_with(|_, draft| {
            draft.quantity = quantity;
            draft.occurred_at = occurred_at;
        })
        .await
    }

    async fn sale_with(&self, change: impl FnOnce(&Kit, &mut SaleDraft)) -> Sale {
        let mut draft = SaleDraft {
            company_id: self.kit.company_id,
            movement_id: Uuid::now_v7(),
            movement_kind: MovementKind::Exit,
            ticket_id: None,
            buyer_id: Some(self.kit.buyer),
            product_id: self.kit.soybean.id,
            quantity: sacks(100),
            occurred_at: moment("2026-03-20T15:00:00Z"),
            harvest_id: Some(self.kit.harvest.id),
        };
        change(&self.kit, &mut draft);
        let sale = Sale::new(draft).unwrap();
        self.save(sale.id(), |changes| {
            changes.sales.push(Stored::New(sale.clone()))
        })
        .await;
        sale
    }

    async fn delivered(&self, contract: &Contract) -> i64 {
        self.repositories
            .contracts
            .totals(self.kit.company_id, &[contract.id()])
            .await
            .unwrap()
            .get(&contract.id())
            .map_or(0, |totals| totals.delivered)
    }

    async fn split(&self, sale: &Sale, lines: &[(&Contract, i64)]) -> Sale {
        self.try_split(sale, lines, None).await.unwrap()
    }

    async fn try_split(
        &self,
        sale: &Sale,
        lines: &[(&Contract, i64)],
        remainder_price_per_sack: Option<i64>,
    ) -> Result<Sale, UseCaseError> {
        SetSaleAllocationsUseCase::new(
            self.repositories.clone(),
            self.kit.ports.clone(),
            self.kit.fiscal_notes.clone(),
        )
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
                remainder_price_per_sack,
                confirm_over_contract: false,
                confirm_end_allocations: false,
                correction: None,
            },
        )
        .await
        .map(|response| response.data)
    }

    async fn fixation(&self, contract: &Contract, sacks_count: i64, price: i64) -> Fixation {
        let fixation = Fixation::new(
            self.kit.company_id,
            contract.id(),
            sacks(sacks_count),
            price,
            date("2026-03-10"),
        )
        .unwrap();
        self.save(fixation.id(), |changes| {
            changes.fixations.push(fixation.clone())
        })
        .await;
        fixation
    }

    async fn receivable(&self, origin: TitleOrigin) -> Option<Title> {
        self.repositories
            .titles
            .by_origins(self.kit.company_id, &[origin])
            .await
            .unwrap()
            .into_iter()
            .next()
    }

    async fn find_sale(&self, id: Uuid) -> Sale {
        self.repositories
            .sales
            .find(self.kit.company_id, id)
            .await
            .unwrap()
            .unwrap()
    }

    async fn settle_behind_its_back(&self, title: &Title, amount: i64) {
        let account = self.kit.account("Caixa", 0);
        self.save(account.id(), |changes| {
            changes.accounts.push(Stored::New(account.clone()))
        })
        .await;
        sqlx::query(
            "INSERT INTO finance.settlements
               (id, company_id, title_id, installment_number, account_id, amount, interest,
                discount, settled_on, created_at, kind)
             VALUES ($1, $2, $3, 1, $4, $5, 0, 0, '2026-03-21', now(), 'payment')",
        )
        .bind(Uuid::now_v7())
        .bind(self.kit.company_id)
        .bind(title.id())
        .bind(account.id())
        .bind(amount)
        .execute(&self.pool)
        .await
        .unwrap();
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
        self.filtered(&SaleFilter {
            unallocated: Some(unallocated),
            ..SaleFilter::default()
        })
        .await
    }

    async fn filtered(&self, filter: &SaleFilter) -> Vec<Uuid> {
        let page = PageRequest::new(None, Some(100)).unwrap();
        let sales = &self.repositories.sales;
        let found = sales
            .list(self.kit.company_id, filter, &page)
            .await
            .unwrap();
        assert_eq!(found.total, found.items.len() as i64);
        found.items.iter().map(Sale::id).collect()
    }

    async fn awaiting_contract(&self, awaiting: bool) -> Vec<Uuid> {
        self.filtered(&SaleFilter {
            awaiting_contract: Some(awaiting),
            ..SaleFilter::default()
        })
        .await
    }

    async fn agreed(&self, change: impl FnOnce(&Kit, &mut Contract)) -> Contract {
        let mut contract = self.kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        );
        change(&self.kit, &mut contract);
        self.save(contract.id(), |changes| {
            changes.contracts.push(Stored::New(contract.clone()))
        })
        .await;
        contract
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
    let sale = pg.sale(sacks(110)).await;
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
async fn the_unallocated_filter_runs_in_sql_and_leaves_canceled_and_producer_sales_out(
    pool: PgPool,
) {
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

    let transfer = Sale::new(SaleDraft {
        company_id: pg.kit.company_id,
        movement_id: Uuid::now_v7(),
        movement_kind: MovementKind::Transfer,
        ticket_id: None,
        buyer_id: Some(pg.kit.producer),
        product_id: pg.kit.soybean.id,
        quantity: sacks(10),
        occurred_at: moment("2026-03-20T15:00:00Z"),
        harvest_id: Some(pg.kit.harvest.id),
    })
    .unwrap();
    pg.save(transfer.id(), |changes| {
        changes.sales.push(Stored::New(transfer.clone()))
    })
    .await;

    assert_eq!(pg.listed(true).await, [partial.id()]);
    let producers = pg
        .repositories
        .sales
        .list(
            pg.kit.company_id,
            &SaleFilter {
                movement_kind: Some(MovementKind::Transfer),
                ..SaleFilter::default()
            },
            &PageRequest::new(None, Some(100)).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(producers.total, 1);
    assert_eq!(producers.items[0].id(), transfer.id());
    let mut others = pg.listed(false).await;
    others.sort();
    let mut expected = vec![whole.id(), canceled.id(), transfer.id()];
    expected.sort();
    assert_eq!(others, expected);
}

/// #159: what the bell counts.
#[sqlx::test(migrations = false)]
async fn a_load_waits_for_a_person_while_its_buyer_has_an_open_contract_of_its_grain(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let load = pg.sale(sacks(100)).await;
    let shared = pg
        .sale_with(|kit, draft| draft.buyer_id = Some(kit.supplier))
        .await;
    pg.agreed(|kit, contract| contract.set_harvest(kit.old_harvest.id))
        .await;
    pg.agreed(|_, contract| contract.close()).await;
    pg.agreed(|_, contract| contract.remove()).await;
    let elsewhere = pg.agreed(|_, _| ()).await;
    sqlx::query("UPDATE finance.contracts SET company_id = gen_random_uuid() WHERE id = $1")
        .bind(elsewhere.id())
        .execute(&pool)
        .await
        .unwrap();
    assert!(pg.awaiting_contract(true).await.is_empty());

    let mut by_value = pg
        .agreed(|_, contract| *contract = contract.clone().by_value(10_000_000))
        .await;
    assert_eq!(pg.awaiting_contract(true).await, [load.id()]);
    by_value.close();
    pg.save(by_value.id(), |changes| {
        changes.contracts.push(Stored::Changed(by_value.clone()))
    })
    .await;
    assert!(pg.awaiting_contract(true).await.is_empty());

    let contract = pg
        .agreed(|kit, contract| contract.set_additional_buyers(vec![kit.supplier]).unwrap())
        .await;
    let waiting = [shared.id(), load.id()];
    assert_eq!(pg.awaiting_contract(true).await, waiting);

    let part = pg.sale(sacks(100)).await;
    pg.split(&part, &[(&contract, sacks(40))]).await;
    let priced = pg.sale(sacks(100)).await;
    pg.try_split(&priced, &[], Some(12_000)).await.unwrap();
    let mut undone = pg.sale(sacks(100)).await;
    undone.cancel().unwrap();
    pg.save(undone.id(), |changes| {
        changes.sales.push(Stored::Changed(undone.clone()))
    })
    .await;
    pg.sale_with(|_, draft| draft.movement_kind = MovementKind::Transfer)
        .await;
    pg.sale_with(|_, draft| draft.buyer_id = None).await;
    pg.sale_with(|_, draft| draft.harvest_id = None).await;
    pg.sale_with(|kit, draft| draft.product_id = kit.corn.id)
        .await;

    assert_eq!(pg.awaiting_contract(true).await, waiting);
    assert_eq!(pg.awaiting_contract(false).await.len(), 7);
}

pub(super) fn load(kit: &Kit, sacks_count: i64) -> MovementRegistered {
    MovementRegistered {
        origin: None,
        grain_debt_action_id: None,
        price_per_sack: None,
        due_on: None,
        residue_of_ticket_id: None,
        reverses_transfer_purpose: None,
        actor_user_id: None,
        covered_quantity: None,
        movement_id: Uuid::now_v7(),
        company_id: kit.company_id,
        product_id: kit.soybean.id,
        category: "grain".to_string(),
        kind: MovementKind::Exit,
        transfer_purpose: None,
        counterparty_id: Some(kit.buyer),
        source_ticket_id: Some(Uuid::now_v7()),
        input_purchase_id: None,
        purchase_id: None,
        reverses_id: None,
        occurred_at: moment("2026-03-20T15:00:00Z"),
        changes: vec![BalanceChange {
            company_id: kit.company_id,
            product_id: kit.soybean.id,
            owner_id: None,
            harvest_id: Some(kit.harvest.id),
            delta: -sacks(sacks_count),
        }],
    }
}

/// With the rule of #159 on.
async fn send(pg: &Pg, movement: &MovementRegistered) -> Result<MovementOutcome, UseCaseError> {
    ApplyMovementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .with_loads_to_contracts()
        .handle(
            &pg.kit.system(),
            ApplyMovementRequest {
                movement: movement.clone(),
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .map(|response| response.data)
}

#[sqlx::test(migrations = false)]
async fn a_load_born_in_its_contract_is_saved_with_its_share_its_bill_and_the_commission(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let brokerage = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id: pg.kit.broker,
            rate: CommissionRate::PerSack(100),
            due_on: Some(date("2026-06-30")),
            on_net: false,
        },
    );
    pg.save(brokerage.id(), |changes| {
        changes.brokerages.push(Stored::New(brokerage.clone()))
    })
    .await;
    let movement = load(&pg.kit, 400);

    let MovementOutcome::SaleRegistered(id) = send(&pg, &movement).await.unwrap() else {
        panic!("the load made no sale");
    };

    let sale = pg.find_sale(id).await;
    assert_eq!(sale.status(), CommercialStatus::Priced);
    assert_eq!(sale.contract_id(), Some(contract.id()));
    let share = sale.whole_allocation().unwrap().id();
    assert_eq!(pg.delivered(&contract).await, sacks(400));
    let bill = pg.receivable(TitleOrigin::SaleAllocation(share)).await;
    assert_eq!(bill.unwrap().amount(), 4_800_000);
    let commission = pg.receivable(TitleOrigin::Brokerage(brokerage.id())).await;
    assert_eq!(commission.unwrap().amount(), 40_000);

    let again = send(&pg, &movement).await.unwrap();
    assert_eq!(again, MovementOutcome::Ignored);
    assert_eq!(pg.delivered(&contract).await, sacks(400));
}

#[sqlx::test(migrations = false)]
async fn two_loads_at_once_never_both_take_what_is_left_of_the_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let loads = [load(&pg.kit, 600), load(&pg.kit, 600)];

    let (first, second) = tokio::join!(send(&pg, &loads[0]), send(&pg, &loads[1]));

    for (movement, outcome) in loads.iter().zip([first, second]) {
        if let Err(error) = outcome {
            assert!(
                matches!(
                    error,
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                ),
                "{error:?}"
            );
            send(&pg, movement).await.unwrap();
        }
    }
    assert_eq!(pg.delivered(&contract).await, sacks(600));
    assert_eq!(pg.awaiting_contract(true).await.len(), 1);
}

async fn on_a_ticket(pg: &Pg) -> Sale {
    pg.sale_with(|_, draft| draft.ticket_id = Some(Uuid::now_v7()))
        .await
}

async fn decided(pg: &Pg, sale: &Sale, next_buyer: Uuid) -> bool {
    pg.repositories
        .sales
        .decided_on_ticket(pg.kit.company_id, sale.ticket_id().unwrap(), next_buyer)
        .await
        .unwrap()
}

/// #159: what makes the load of a corrected ticket wait for a person.
#[sqlx::test(migrations = false)]
async fn a_ticket_keeps_what_a_person_decided_on_its_load(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (company, buyer) = (pg.kit.company_id, pg.kit.buyer);
    let contract = pg.contract(Pricing::ToBeFixed).await;
    let whole = [(&contract, sacks(100))];

    let placed = pg.split(&on_a_ticket(&pg).await, &whole).await;
    let undone = pg.split(&on_a_ticket(&pg).await, &whole).await;
    let undone = reverse_ticket(&pg, undone).await;
    for sale in [&on_a_ticket(&pg).await, &placed, &undone] {
        assert!(!decided(&pg, sale, buyer).await);
        assert!(decided(&pg, sale, pg.kit.supplier).await);
    }
    let without_buyer = pg
        .sale_with(|_, draft| {
            draft.ticket_id = Some(Uuid::now_v7());
            draft.buyer_id = None;
        })
        .await;
    assert!(!decided(&pg, &without_buyer, buyer).await);

    let taken_out = pg.split(&placed, &[]).await;
    let divided = pg
        .split(&on_a_ticket(&pg).await, &[(&contract, sacks(40))])
        .await;
    assert!(decided(&pg, &divided, buyer).await);
    let divided = reverse_ticket(&pg, divided).await;
    let priced = pg
        .try_split(&on_a_ticket(&pg).await, &[], Some(12_000))
        .await
        .unwrap();
    let canceled = on_a_ticket(&pg).await;
    CancelSaleUseCase::new(pg.repositories.clone())
        .handle(&pg.owner, CancelSaleRequest { id: canceled.id() })
        .await
        .unwrap();
    for sale in [&taken_out, &divided, &priced, &canceled] {
        assert!(decided(&pg, sale, buyer).await);
    }

    let ticket = divided.ticket_id().unwrap();
    for (company, ticket) in [(Uuid::now_v7(), ticket), (company, Uuid::now_v7())] {
        let sales = &pg.repositories.sales;
        assert!(
            !sales
                .decided_on_ticket(company, ticket, buyer)
                .await
                .unwrap()
        );
    }
}

async fn pay(pg: &Pg, title: &Title, amounts: &[i64]) -> Vec<Settlement> {
    let account = pg.kit.account(&unique_name("Caixa"), 0);
    pg.save(account.id(), |changes| {
        changes.accounts.push(Stored::New(account.clone()))
    })
    .await;
    let mut payments = Vec::new();
    for amount in amounts {
        let payment = RegisterSettlementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.owner,
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id: title.id(),
                    version: None,
                    installment_number: 1,
                    account_id: account.id(),
                    amount: *amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-03-21"),
                },
            )
            .await
            .unwrap()
            .data;
        payments.push(payment);
    }
    payments
}

async fn reverse_payment(pg: &Pg, payment: &Settlement) {
    try_reverse_payment(pg, payment).await.unwrap();
}

async fn try_reverse_payment(pg: &Pg, payment: &Settlement) -> Result<(), UseCaseError> {
    reverse_payment_of(pg, payment, None).await
}

async fn reverse_payment_of(
    pg: &Pg,
    payment: &Settlement,
    load: Option<Uuid>,
) -> Result<(), UseCaseError> {
    RemoveSettlementUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .stating_correction(Some(false))
        .of_load(load)
        .handle(
            &pg.owner,
            RemoveSettlementRequest {
                id: payment.id(),
                reason: "Venda desfeita.".to_string(),
            },
        )
        .await
        .map(|_| ())
}

/// Whether each bill is "Estornada", and what it still has open.
async fn bills(pg: &Pg, titles: &[&Title]) -> Vec<(bool, i64)> {
    let mut found = Vec::new();
    for title in titles {
        let stored = pg
            .repositories
            .titles
            .find_any(pg.kit.company_id, title.id())
            .await
            .unwrap()
            .unwrap();
        found.push((stored.is_reversed(), stored.open_amount()));
    }
    found
}

#[sqlx::test(migrations = false)]
async fn only_the_last_payment_of_an_undone_part_retires_its_bill_and_no_other(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg
        .try_split(&sale, &[(&contract, sacks(60))], Some(6_000))
        .await
        .unwrap();
    let share = saved.allocation_of(contract.id()).unwrap().id();
    let part = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    let rest = pg.receivable(TitleOrigin::Sale(sale.id())).await.unwrap();
    let of_part = pay(&pg, &part, &[1_000, 2_000]).await;
    let of_rest = pay(&pg, &rest, &[5_000]).await;
    let undone = reverse_ticket(&pg, saved).await;
    assert_eq!(undone.status(), CommercialStatus::Reverted);
    let rest_open = rest.amount() - 5_000;

    reverse_payment(&pg, &of_part[0]).await;
    assert_eq!(
        bills(&pg, &[&part, &rest]).await,
        [(false, part.amount() - 2_000), (false, rest_open)]
    );
    reverse_payment(&pg, &of_part[1]).await;
    assert_eq!(
        bills(&pg, &[&part, &rest]).await,
        [(true, 0), (false, rest_open)]
    );
    reverse_payment(&pg, &of_rest[0]).await;
    assert_eq!(bills(&pg, &[&part, &rest]).await, [(true, 0), (true, 0)]);
}

/// A sale split 60/40 between two contracts with a broker, 100 cents and 50 cents a sack.
struct Brokered {
    contracts: [Contract; 2],
    sale: Sale,
    parts: [Title; 2],
    broker_bills: [Title; 2],
}

async fn brokered_split(pg: &Pg) -> Brokered {
    let mut contracts = Vec::new();
    let mut brokerages = Vec::new();
    for per_sack in [100, 50] {
        let contract = pg.contract(Pricing::Fixed(12_000)).await;
        let brokerage = Brokerage::new(
            pg.kit.company_id,
            contract.id(),
            BrokerageTerms {
                broker_id: pg.kit.broker,
                rate: CommissionRate::PerSack(per_sack),
                due_on: Some(date("2026-06-30")),
                on_net: false,
            },
        );
        pg.save(brokerage.id(), |changes| {
            changes.brokerages.push(Stored::New(brokerage.clone()))
        })
        .await;
        contracts.push(contract);
        brokerages.push(brokerage.id());
    }
    let sale = pg.sale(sacks(100)).await;
    let saved = pg
        .split(
            &sale,
            &[(&contracts[0], sacks(60)), (&contracts[1], sacks(40))],
        )
        .await;
    let mut parts = Vec::new();
    let mut broker_bills = Vec::new();
    for (contract, brokerage) in contracts.iter().zip(brokerages) {
        let share = saved.allocation_of(contract.id()).unwrap().id();
        parts.push(
            pg.receivable(TitleOrigin::SaleAllocation(share))
                .await
                .unwrap(),
        );
        broker_bills.push(
            pg.receivable(TitleOrigin::Brokerage(brokerage))
                .await
                .unwrap(),
        );
    }
    Brokered {
        contracts: contracts.try_into().unwrap(),
        sale: saved,
        parts: parts.try_into().unwrap(),
        broker_bills: broker_bills.try_into().unwrap(),
    }
}

async fn had_payment(pool: &PgPool) -> Vec<Option<bool>> {
    sqlx::query_scalar("SELECT had_payment FROM finance.commission_reversals")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn commission_statuses(pool: &PgPool) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT status, value FROM finance.commissions
         WHERE origin = 'sale_allocation' ORDER BY value DESC",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_part_whose_last_payment_is_reversed_leaves_only_its_contract_with_its_commission(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let first = pay(&pg, &split.parts[0], &[1_000, 2_000]).await;
    pay(&pg, &split.parts[1], &[3_000]).await;
    assert_eq!(
        reverse_ticket(&pg, split.sale.clone()).await.status(),
        CommercialStatus::Reverted
    );

    reverse_payment(&pg, &first[0]).await;
    assert_eq!(pg.delivered(&split.contracts[0]).await, sacks(60));
    reverse_payment(&pg, &first[1]).await;

    assert_eq!(pg.delivered(&split.contracts[0]).await, 0);
    assert_eq!(pg.delivered(&split.contracts[1]).await, sacks(40));
    let sale = pg.find_sale(split.sale.id()).await;
    assert_eq!(sale.status(), CommercialStatus::Reverted);
    assert_eq!(sale.allocations().active().len(), 1);
    assert_eq!(sale.unallocated_quantity(), 0);
    assert_eq!(
        commission_statuses(&pool).await,
        [
            ("reversed".to_string(), 6_000),
            ("earned".to_string(), 2_000)
        ]
    );
    assert!(rows(&pool, "broker_debit_proposals").await.is_empty());
    assert_eq!(had_payment(&pool).await, [Some(false)]);
    let [gone, kept] = &split.broker_bills;
    assert_eq!(pg.receivable(gone.origin()).await, None);
    assert_eq!(
        pg.receivable(kept.origin()).await.unwrap().amount(),
        kept.amount()
    );
}

#[sqlx::test(migrations = false)]
async fn a_paid_commission_of_a_released_part_is_only_proposed_as_the_brokers_debit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let received = pay(&pg, &split.parts[0], &[1_000]).await;
    pay(&pg, &split.broker_bills[0], &[6_000]).await;
    reverse_ticket(&pg, split.sale.clone()).await;
    let titles = rows(&pool, "titles").await.len();

    reverse_payment(&pg, &received[0]).await;

    let proposed: Vec<(Uuid, i64)> =
        sqlx::query_as("SELECT broker_id, amount FROM finance.broker_debit_proposals")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(proposed, [(pg.kit.broker, 6_000)]);
    assert_eq!(had_payment(&pool).await, [Some(true)]);
    assert_eq!(rows(&pool, "titles").await.len(), titles);
    let kept = pg.receivable(split.broker_bills[0].origin()).await.unwrap();
    assert_eq!((kept.amount(), kept.settled()), (6_000, 6_000));
    assert_eq!(pg.delivered(&split.contracts[0]).await, 0);
}

#[sqlx::test(migrations = false)]
async fn the_brokers_payment_undone_after_the_part_takes_his_bill_with_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let received = pay(&pg, &split.parts[0], &[1_000]).await;
    let paid = pay(&pg, &split.broker_bills[0], &[2_000, 4_000]).await;
    reverse_ticket(&pg, split.sale.clone()).await;
    reverse_payment(&pg, &received[0]).await;
    let origin = split.broker_bills[0].origin();

    reverse_payment(&pg, &paid[1]).await;
    let kept = pg.receivable(origin).await.unwrap();
    assert_eq!((kept.amount(), kept.settled()), (2_000, 2_000));
    assert_eq!(
        debit_events(&pool).await,
        [(1, "reduced".to_string(), 2_000)]
    );
    reverse_payment(&pg, &paid[0]).await;

    assert_eq!(pg.receivable(origin).await, None);
    assert_eq!(
        debit_events(&pool).await[1..],
        [(2, "canceled".to_string(), 0)]
    );
}

async fn debit_events(pool: &PgPool) -> Vec<(i16, String, i64)> {
    sqlx::query_as("SELECT seq, kind, amount FROM finance.broker_debit_events ORDER BY seq")
        .fetch_all(pool)
        .await
        .unwrap()
}

/// The debit confirmed, with its bill, as a later release leaves them.
async fn confirm_debit(pg: &Pg) -> Title {
    let (proposal_id, amount): (Uuid, i64) =
        sqlx::query_as("SELECT id, amount FROM finance.broker_debit_proposals")
            .fetch_one(&pg.pool)
            .await
            .unwrap();
    let category_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM finance.categories WHERE company_id = $1 AND name = 'Outras receitas'",
    )
    .bind(pg.kit.company_id)
    .fetch_one(&pg.pool)
    .await
    .unwrap();
    let bill = Title::new(TitleDraft {
        company_id: pg.kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(pg.kit.broker),
        description: "Devolução de comissão",
        category_id,
        origin: TitleOrigin::BrokerDebit(proposal_id),
        installments: vec![InstallmentDraft {
            due_on: date("2026-07-10"),
            amount,
        }],
    })
    .unwrap();
    pg.save(bill.id(), |changes| {
        changes.titles.push(Stored::New(bill.clone()))
    })
    .await;
    sqlx::query(
        "INSERT INTO finance.broker_debit_events
           (id, company_id, proposal_id, seq, kind, amount, title_id, created_by, created_at)
         VALUES (gen_random_uuid(), $1, $2, 1, 'confirmed', $3, $4, gen_random_uuid(), now())",
    )
    .bind(pg.kit.company_id)
    .bind(proposal_id)
    .bind(amount)
    .bind(bill.id())
    .execute(&pg.pool)
    .await
    .unwrap();
    bill
}

#[sqlx::test(migrations = false)]
async fn a_confirmed_debit_falls_with_its_bill_and_waits_once_something_is_received(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let received = pay(&pg, &split.parts[0], &[1_000]).await;
    let paid = pay(&pg, &split.broker_bills[0], &[2_000, 4_000]).await;
    reverse_ticket(&pg, split.sale.clone()).await;
    reverse_payment(&pg, &received[0]).await;
    let bill = confirm_debit(&pg).await;
    let left = async || {
        let bill = pg.receivable(bill.origin()).await;
        bill.map(|bill| (bill.amount(), bill.settled()))
    };

    reverse_payment(&pg, &paid[0]).await;
    assert_eq!(left().await, Some((4_000, 0)));
    let given_back = pay(&pg, &bill, &[1_000]).await;
    reverse_payment(&pg, &paid[1]).await;
    assert_eq!(left().await, Some((4_000, 1_000)));
    reverse_payment(&pg, &given_back[0]).await;

    assert_eq!(left().await, None);
    assert_eq!(
        debit_events(&pool).await,
        [
            (1, "confirmed".to_string(), 6_000),
            (2, "reduced".to_string(), 4_000),
            (3, "to_check".to_string(), 0),
            (4, "canceled".to_string(), 0)
        ]
    );
}

/// Reverses both at once: who loses to the other does it again.
async fn reverse_at_once(pg: &Pg, payments: [&Settlement; 2]) {
    let (one, other) = tokio::join!(
        try_reverse_payment(pg, payments[0]),
        try_reverse_payment(pg, payments[1])
    );
    assert!(one.is_ok() || other.is_ok(), "{one:?} {other:?}");
    for (outcome, payment) in [one, other].into_iter().zip(payments) {
        if let Err(error) = outcome {
            assert!(
                matches!(
                    error,
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                ),
                "{error:?}"
            );
            reverse_payment(pg, payment).await;
        }
    }
}

#[sqlx::test(migrations = false)]
async fn two_payments_of_the_broker_undone_at_once_cancel_the_debit(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let received = pay(&pg, &split.parts[0], &[1_000]).await;
    let paid = pay(&pg, &split.broker_bills[0], &[2_000, 4_000]).await;
    reverse_ticket(&pg, split.sale.clone()).await;
    reverse_payment(&pg, &received[0]).await;

    reverse_at_once(&pg, [&paid[0], &paid[1]]).await;

    assert_eq!(pg.receivable(split.broker_bills[0].origin()).await, None);
    assert_eq!(
        debit_events(&pool).await[1..],
        [(2, "canceled".to_string(), 0)]
    );
}

#[sqlx::test(migrations = false)]
async fn two_people_reversing_the_payments_of_two_parts_at_once_release_both(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let split = brokered_split(&pg).await;
    let first = pay(&pg, &split.parts[0], &[1_000]).await;
    let second = pay(&pg, &split.parts[1], &[2_000]).await;
    reverse_ticket(&pg, split.sale.clone()).await;

    reverse_at_once(&pg, [&first[0], &second[0]]).await;

    for contract in &split.contracts {
        assert_eq!(pg.delivered(contract).await, 0);
    }
    assert_eq!(
        commission_statuses(&pool).await,
        [
            ("reversed".to_string(), 6_000),
            ("reversed".to_string(), 2_000)
        ]
    );
    assert_eq!(rows(&pool, "commission_reversals").await.len(), 2);
    assert!(
        pg.find_sale(split.sale.id())
            .await
            .allocations()
            .active()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn an_undo_that_read_a_payment_reversed_since_is_refused_and_retires_the_bill_when_it_runs_again(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.try_split(&sale, &[], Some(6_000)).await.unwrap();
    let bill = pg.receivable(TitleOrigin::Sale(sale.id())).await.unwrap();
    let payment = pay(&pg, &bill, &[4_000]).await;
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        sale.id(),
    ));
    undo_sale(
        &pg.repositories,
        &pg.owner,
        saved.clone(),
        asked_by(&pg.owner, ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();

    reverse_payment(&pg, &payment[0]).await;
    let late = pg.repositories.unit_of_work.commit(changes).await;

    assert!(
        matches!(late, Err(RepositoryError::Conflict(_))),
        "{late:?}"
    );
    assert_eq!(bills(&pg, &[&bill]).await, [(false, bill.amount())]);
    let undone = reverse_ticket(&pg, saved).await;
    assert_eq!(undone.status(), CommercialStatus::Canceled);
    assert_eq!(bills(&pg, &[&bill]).await, [(true, 0)]);
}

/// Two whole loads of 100 sacks priced by one fixation, 1,200,000 cents each in its bill.
async fn fixation_loads(pg: &Pg) -> (Contract, [Sale; 2], Title) {
    let contract = pg.contract(Pricing::ToBeFixed).await;
    let fixation = pg.fixation(&contract, 200, 12_000).await;
    let mut sales = Vec::new();
    for _ in 0..2 {
        let sale = pg.sale(sacks(100)).await;
        sales.push(pg.split(&sale, &[(&contract, sacks(100))]).await);
    }
    let bill = pg
        .receivable(TitleOrigin::Fixation(fixation.id()))
        .await
        .unwrap();
    assert_eq!(bill.amount(), 2_400_000);
    (contract, sales.try_into().unwrap(), bill)
}

#[sqlx::test(migrations = false)]
async fn two_people_reversing_two_payments_of_one_fixation_take_its_undone_load_out_once(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let (_, [standing, load], bill) = fixation_loads(&pg).await;
    let payments = pay(&pg, &bill, &[800_000, 700_000]).await;
    let undone = reverse_ticket(&pg, load).await;
    assert_eq!(undone.status(), CommercialStatus::Reverted);
    assert!(matches!(
        try_reverse_payment(&pg, &payments[0]).await,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "load_sale_id",
            ..
        }))
    ));

    let named = Some(undone.id());
    let (one, other) = tokio::join!(
        reverse_payment_of(&pg, &payments[0], named),
        reverse_payment_of(&pg, &payments[1], named)
    );

    assert!(one.is_ok() != other.is_ok(), "{one:?} {other:?}");
    let late = if one.is_ok() {
        &payments[1]
    } else {
        &payments[0]
    };
    assert_eq!(
        pg.find_sale(undone.id()).await.status(),
        CommercialStatus::Canceled
    );
    reverse_payment(&pg, late).await;
    assert_eq!(bills(&pg, &[&bill]).await, [(false, 1_200_000)]);
    assert_eq!(
        pg.find_sale(standing.id()).await.status(),
        CommercialStatus::Priced
    );
}

/// One undone load priced by two fixations, half each, with a payment on both bills.
async fn load_of_two_fixations(pg: &Pg) -> (Sale, [Title; 2], [Settlement; 2]) {
    let contract = pg.contract(Pricing::ToBeFixed).await;
    let mut fixations = Vec::new();
    for price in [12_000, 13_000] {
        fixations.push(pg.fixation(&contract, 50, price).await);
    }
    let sale = pg.sale(sacks(100)).await;
    let load = pg.split(&sale, &[(&contract, sacks(100))]).await;
    let mut bills = Vec::new();
    let mut payments = Vec::new();
    for fixation in &fixations {
        let origin = TitleOrigin::Fixation(fixation.id());
        let bill = pg.receivable(origin).await.unwrap();
        payments.extend(pay(pg, &bill, &[100_000]).await);
        bills.push(bill);
    }
    assert_eq!([bills[0].amount(), bills[1].amount()], [600_000, 650_000]);
    let undone = reverse_ticket(pg, load).await;
    assert_eq!(undone.status(), CommercialStatus::Reverted);
    (
        undone,
        bills.try_into().unwrap(),
        payments.try_into().unwrap(),
    )
}

#[sqlx::test(migrations = false)]
async fn two_people_reversing_the_payments_of_two_fixations_of_one_load_take_it_out(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (load, [first, second], payments) = load_of_two_fixations(&pg).await;

    let (one, other) = tokio::join!(
        try_reverse_payment(&pg, &payments[0]),
        try_reverse_payment(&pg, &payments[1])
    );

    assert!(one.is_ok() || other.is_ok(), "{one:?} {other:?}");
    for (outcome, payment) in [(one, &payments[0]), (other, &payments[1])] {
        if let Err(error) = outcome {
            assert!(
                matches!(
                    error,
                    UseCaseError::Repository(RepositoryError::Conflict(_))
                ),
                "{error:?}"
            );
            reverse_payment(&pg, payment).await;
        }
    }
    assert_eq!(
        pg.find_sale(load.id()).await.status(),
        CommercialStatus::Canceled
    );
    assert_eq!(
        bills(&pg, &[&first, &second]).await,
        [(false, 0), (false, 0)]
    );
}

#[sqlx::test(migrations = false)]
async fn a_reversal_that_read_the_loads_other_bill_still_paid_is_refused(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (load, [first, second], [paid_first, paid_second]) = load_of_two_fixations(&pg).await;
    let mut stale = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        second.id(),
    ));
    let mut bill = pg.receivable(second.origin()).await.unwrap();
    bill.unsettle(1, paid_second.amount()).unwrap();
    stale.titles.push(Stored::Changed(bill));
    retire_undone(
        &pg.repositories,
        &pg.owner,
        PaidLoad::Named(None),
        &mut stale,
    )
    .await
    .unwrap();
    let written: Vec<Uuid> = stale.titles.iter().map(|one| one.entity().id()).collect();
    assert_eq!(written, [second.id(), first.id()]);

    reverse_payment(&pg, &paid_first).await;
    let late = pg.repositories.unit_of_work.commit(stale).await;

    assert!(
        matches!(late, Err(RepositoryError::Conflict(_))),
        "{late:?}"
    );
    reverse_payment(&pg, &paid_second).await;
    assert_eq!(
        pg.find_sale(load.id()).await.status(),
        CommercialStatus::Canceled
    );
}

#[sqlx::test(migrations = false)]
async fn an_undo_that_read_a_fixations_payment_reversed_since_is_refused(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (_, [_, load], bill) = fixation_loads(&pg).await;
    let payment = pay(&pg, &bill, &[1_500_000]).await;
    let mut changes = Changes::audited(ActionPerformed::new(
        &Caller::system(None),
        "finance.test",
        "test",
        load.id(),
    ));
    undo_sale(
        &pg.repositories,
        &pg.owner,
        load.clone(),
        asked_by(&pg.owner, ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();

    reverse_payment(&pg, &payment[0]).await;
    let late = pg.repositories.unit_of_work.commit(changes).await;

    assert!(
        matches!(late, Err(RepositoryError::Conflict(_))),
        "{late:?}"
    );
    let undone = reverse_ticket(&pg, load).await;
    assert_eq!(undone.status(), CommercialStatus::Canceled);
    assert_eq!(bills(&pg, &[&bill]).await, [(false, 1_200_000)]);
}

async fn reverse_ticket(pg: &Pg, sale: Sale) -> Sale {
    let mut changes = Changes::default();
    let undone = undo_sale(
        &pg.repositories,
        &pg.owner,
        sale,
        asked_by(&pg.owner, ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();
    pg.save(undone.sale.id(), |all| {
        all.periods.extend(changes.periods);
        all.offsets.extend(changes.offsets);
        all.settlements.extend(changes.settlements);
        all.titles.extend(changes.titles);
        all.sales.extend(changes.sales);
    })
    .await;
    pg.find_sale(undone.sale.id()).await
}

#[sqlx::test(migrations = false)]
async fn the_unallocated_list_hides_only_the_part_a_reversal_undid(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let mut undone = Vec::new();
    for (lines, share_paid) in [
        (vec![(&contract, sacks(60))], false),
        (vec![(&contract, sacks(60))], true),
        (Vec::new(), false),
    ] {
        let sale = pg.sale(sacks(100)).await;
        let saved = pg.try_split(&sale, &lines, Some(6_000)).await.unwrap();
        let paid = if share_paid {
            TitleOrigin::SaleAllocation(saved.allocation_of(contract.id()).unwrap().id())
        } else {
            TitleOrigin::Sale(sale.id())
        };
        let mut receivable = pg.receivable(paid).await.unwrap();
        receivable.settle(1, 1_000).unwrap();
        pg.save(receivable.id(), |changes| {
            changes.titles.push(Stored::Changed(receivable.clone()))
        })
        .await;
        undone.push(reverse_ticket(&pg, saved).await);
    }

    assert!(
        undone
            .iter()
            .all(|sale| sale.status() == CommercialStatus::Reverted)
    );
    assert_eq!(
        undone
            .iter()
            .map(Sale::unallocated_quantity)
            .collect::<Vec<_>>(),
        [sacks(40), 0, sacks(100)]
    );
    let mut listed = pg.listed(true).await;
    listed.sort();
    let mut expected = vec![undone[0].id(), undone[2].id()];
    expected.sort();
    assert_eq!(listed, expected);
    assert_eq!(pg.listed(false).await, [undone[1].id()]);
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

#[sqlx::test(migrations = false)]
async fn a_ticket_reversal_undoes_each_open_part_and_keeps_the_settled_one(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let fixed = pg.contract(Pricing::Fixed(12_000)).await;
    let to_be_fixed = pg.contract(Pricing::ToBeFixed).await;
    let fixation = pg.fixation(&to_be_fixed, 30, 13_000).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg
        .split(&sale, &[(&fixed, sacks(40)), (&to_be_fixed, sacks(30))])
        .await;
    let share = saved.allocation_of(fixed.id()).unwrap().id();
    let mut own = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    own.settle(1, 1_000).unwrap();
    pg.save(own.id(), |changes| {
        changes.titles.push(Stored::Changed(own.clone()))
    })
    .await;

    let mut changes = Changes::default();
    let waiting = saved.allocation_of(to_be_fixed.id()).unwrap().id();
    let undone = undo_sale(
        &pg.repositories,
        &pg.owner,
        saved,
        asked_by(&pg.owner, ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();
    pg.save(sale.id(), |all| {
        all.periods.extend(changes.periods);
        all.offsets.extend(changes.offsets);
        all.settlements.extend(changes.settlements);
        all.titles.extend(changes.titles);
        all.sales.extend(changes.sales);
    })
    .await;

    assert_eq!(undone.sale.status(), CommercialStatus::Reverted);
    assert_eq!(
        undone.commissions,
        [CommissionOrigin::SaleAllocation(waiting)]
    );
    let receivable = pg
        .receivable(TitleOrigin::Fixation(fixation.id()))
        .await
        .unwrap();
    assert_eq!(
        (receivable.amount(), receivable.open_amount()),
        (30 * 13_000, 0)
    );
    let used = pg
        .repositories
        .fixations
        .used(pg.kit.company_id, &[fixation.id()])
        .await
        .unwrap();
    assert!(!used.contains_key(&fixation.id()));
    assert_eq!(pg.delivered(&fixed).await, sacks(40));
    assert_eq!(pg.delivered(&to_be_fixed).await, 0);
    let stored = pg
        .repositories
        .sales
        .find(pg.kit.company_id, sale.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status(), CommercialStatus::Reverted);
    assert_eq!(stored.allocations().active().len(), 1);
    assert_eq!(stored.unpriced_quantity(), sacks(60));
    let kept = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    assert_eq!(kept.settled(), 1_000);
}

#[sqlx::test(migrations = false)]
async fn a_receivable_settled_after_it_was_read_is_never_removed_by_the_split(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let fixed = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&fixed, sacks(40))]).await;
    let share = saved.allocation_of(fixed.id()).unwrap().id();
    let receivable = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    pg.settle_behind_its_back(&receivable, 1_000).await;

    let result = pg.try_split(&saved, &[(&fixed, sacks(30))], None).await;

    assert!(matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert!(
        pg.receivable(TitleOrigin::SaleAllocation(share))
            .await
            .is_some()
    );
    assert_eq!(pg.find_sale(sale.id()).await, saved);
}

#[sqlx::test(migrations = false)]
async fn a_correction_ends_the_shares_corrected_with_its_note(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract(Pricing::Fixed(12_000)).await;
    let twin = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&first, sacks(100))]).await;
    let old = saved.allocation_of(first.id()).unwrap().id();
    pg.kit
        .fiscal_notes
        .issue_for_sale(pg.kit.company_id, saved.id());

    SetSaleAllocationsUseCase::new(
        pg.repositories.clone(),
        pg.kit.ports.clone(),
        pg.kit.fiscal_notes.clone(),
    )
    .handle(
        &pg.owner,
        SetSaleAllocationsRequest {
            id: saved.id(),
            version: saved.version(),
            allocations: vec![LineRequest {
                contract_id: twin.id(),
                quantity: sacks(100),
            }],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: true,
            correction: Some("Contrato trocado na digitação".to_string()),
        },
    )
    .await
    .unwrap();

    let ended: (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT end_reason, correction_note FROM finance.sale_allocations WHERE id = $1",
    )
    .bind(old)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        ended,
        (
            Some("corrected".to_string()),
            Some("Contrato trocado na digitação".to_string())
        )
    );
}

/// The buyer of the load, an additional buyer of the contract it went to, the broker of the one it
/// left and who had left that one: the ones the history names.
#[sqlx::test(migrations = false)]
async fn whoever_is_forgotten_takes_the_note_of_the_corrected_load_with_him(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let first = pg.contract(Pricing::ToBeFixed).await;
    let twin = pg.contract(Pricing::ToBeFixed).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&first, sacks(100))]).await;
    pg.split(&saved, &[(&twin, sacks(100))]).await;
    for (sql, contract, partner_id) in [
        (
            "INSERT INTO finance.contract_buyers (contract_id, partner_id, company_id, added_at)
             VALUES ($1, $2, $3, now())",
            &twin,
            pg.kit.supplier,
        ),
        (
            "INSERT INTO finance.brokerages
               (id, contract_id, broker_id, company_id, rate_kind, rate_value, ended_at, created_at)
             VALUES (gen_random_uuid(), $1, $2, $3, 'per_sack', 10, now(), now())",
            &first,
            pg.kit.broker,
        ),
        (
            "UPDATE finance.contracts SET former_partner_ids = ARRAY[$2]::uuid[]
             WHERE id = $1 AND company_id = $3",
            &first,
            pg.kit.carrier,
        ),
    ] {
        sqlx::query(sql)
            .bind(contract.id())
            .bind(partner_id)
            .bind(pg.kit.company_id)
            .execute(&pool)
            .await
            .unwrap();
    }
    let note_without = async |actor: Actor, partner_id: Uuid| {
        sqlx::query(
            "UPDATE finance.sale_allocations
             SET end_reason = 'corrected', correction_note = 'Contrato trocado'
             WHERE ended_at IS NOT NULL",
        )
        .execute(&pool)
        .await
        .unwrap();
        ForgetEncontroReasonsUseCase::new(pg.repositories.clone())
            .handle(&actor, partner_id, inbox("finance.PartnerPurged"))
            .await
            .unwrap();
        let note: String = sqlx::query_scalar(
            "SELECT correction_note FROM finance.sale_allocations WHERE ended_at IS NOT NULL",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        note
    };

    assert_eq!(
        note_without(pg.kit.system(), Uuid::now_v7()).await,
        "Contrato trocado"
    );
    assert_eq!(
        note_without(system(Uuid::now_v7()), pg.kit.buyer).await,
        "Contrato trocado"
    );
    for partner_id in [pg.kit.buyer, pg.kit.supplier, pg.kit.broker, pg.kit.carrier] {
        assert_eq!(
            note_without(pg.kit.system(), partner_id).await,
            "Removido a pedido do titular"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn a_split_and_a_note_that_read_the_same_sale_never_both_go_through(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let company_id = pg.kit.company_id;
    let noted = pg.sale(sacks(100)).await;
    let split_first = pg.sale(sacks(100)).await;
    let claim =
        |company_id, sale: &Sale| claim_sale_version(&pool, company_id, sale.id(), sale.version());

    assert_eq!(claim(Uuid::now_v7(), &noted).await.unwrap(), None);
    assert_eq!(
        claim(company_id, &noted).await.unwrap(),
        Some(noted.movement_id())
    );
    assert_eq!(claim(company_id, &noted).await.unwrap(), None);
    let late_split = pg.try_split(&noted, &[(&contract, sacks(60))], None).await;
    pg.split(&split_first, &[(&contract, sacks(60))]).await;

    assert!(matches!(
        late_split,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(claim(company_id, &split_first).await.unwrap(), None);
}

#[sqlx::test(migrations = false)]
async fn a_fixation_receivable_settled_after_it_was_read_never_shrinks_below_it(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let to_be_fixed = pg.contract(Pricing::ToBeFixed).await;
    let fixation = pg.fixation(&to_be_fixed, 100, 60_000).await;
    let sale = pg.sale(sacks(120)).await;
    let saved = pg.split(&sale, &[(&to_be_fixed, sacks(100))]).await;
    let receivable = pg
        .receivable(TitleOrigin::Fixation(fixation.id()))
        .await
        .unwrap();
    assert_eq!(receivable.amount(), 6_000_000);
    pg.settle_behind_its_back(&receivable, 4_200_000).await;

    let result = pg
        .try_split(&saved, &[(&to_be_fixed, sacks(50))], None)
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(
        pg.receivable(TitleOrigin::Fixation(fixation.id()))
            .await
            .unwrap()
            .amount(),
        6_000_000
    );
}

#[sqlx::test(migrations = false)]
async fn a_patch_ending_a_split_refuses_a_payment_on_a_fed_fixation_receivable_it_read_unpaid(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let to_be_fixed = pg.contract(Pricing::ToBeFixed).await;
    let fixation = pg.fixation(&to_be_fixed, 100, 60_000).await;
    let sale = pg.sale(sacks(120)).await;
    let saved = pg.split(&sale, &[(&to_be_fixed, sacks(60))]).await;
    let other = pg.sale(sacks(120)).await;
    pg.split(&other, &[(&to_be_fixed, sacks(40))]).await;
    let receivable = pg
        .receivable(TitleOrigin::Fixation(fixation.id()))
        .await
        .unwrap();
    assert_eq!(receivable.amount(), 6_000_000);
    pg.settle_behind_its_back(&receivable, 1_000).await;

    let result = UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.owner,
            UpdateSaleRequest {
                id: saved.id(),
                buyer_id: None,
                price_per_sack: Some(6_500),
                contract_id: None,
                due_on: None,
                version: Some(saved.version()),
                confirm_end_allocations: Some(true),
                confirm_over_contract: None,
            },
        )
        .await;

    assert!(matches!(
        result,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(pg.find_sale(sale.id()).await, saved);
    assert_eq!(
        pg.receivable(TitleOrigin::Fixation(fixation.id()))
            .await
            .unwrap()
            .amount(),
        6_000_000
    );
}

#[sqlx::test(migrations = false)]
async fn a_legacy_sale_receivable_and_the_remainders_new_one_are_swapped_in_one_commit(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let fixed = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&fixed, sacks(100))]).await;
    let share = saved.allocation_of(fixed.id()).unwrap().id();
    let legacy = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    sqlx::query("UPDATE finance.titles SET origin = 'sale', origin_id = $2 WHERE id = $1")
        .bind(legacy.id())
        .bind(sale.id())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE finance.sales SET status = 'pending' WHERE id = $1")
        .bind(sale.id())
        .execute(&pool)
        .await
        .unwrap();
    let pending = pg.find_sale(sale.id()).await;

    let split = pg
        .try_split(&pending, &[(&fixed, sacks(60))], Some(6_000))
        .await
        .unwrap();

    let remainder = pg.receivable(TitleOrigin::Sale(sale.id())).await.unwrap();
    assert_ne!(remainder.id(), legacy.id());
    assert_eq!(remainder.amount(), 40 * 6_000);
    let new_share = split.allocation_of(fixed.id()).unwrap().id();
    assert_eq!(
        pg.receivable(TitleOrigin::SaleAllocation(new_share))
            .await
            .unwrap()
            .amount(),
        60 * 12_000
    );
    assert_eq!(remainder.origin_seq(), 2);
    let kept_reversed: bool = sqlx::query_scalar(
        "SELECT deleted_at IS NULL AND reversed_by_offset_id IS NOT NULL
         FROM finance.titles WHERE id = $1",
    )
    .bind(legacy.id())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(kept_reversed);
}

async fn legacy_whole_sale(pg: &Pg) -> (Contract, Sale) {
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let brokerage = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id: pg.kit.broker,
            rate: CommissionRate::PerSack(10),
            due_on: Some(date("2026-06-30")),
            on_net: false,
        },
    );
    pg.save(brokerage.id(), |changes| {
        changes.brokerages.push(Stored::New(brokerage.clone()))
    })
    .await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&contract, sacks(100))]).await;
    let share = saved.allocation_of(contract.id()).unwrap().id();
    sqlx::query(
        "UPDATE finance.titles SET origin = 'sale', origin_id = $1
         WHERE origin = 'sale_allocation' AND origin_id = $2",
    )
    .bind(sale.id())
    .bind(share)
    .execute(&pg.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE finance.commissions SET origin = 'sale', origin_id = $1
         WHERE origin = 'sale_allocation' AND origin_id = $2",
    )
    .bind(sale.id())
    .bind(share)
    .execute(&pg.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE finance.sale_items SET allocation_id = NULL WHERE sale_id = $1")
        .bind(sale.id())
        .execute(&pg.pool)
        .await
        .unwrap();
    (contract, saved)
}

async fn live_receivables(pg: &Pg, sale_id: Uuid) -> Vec<(String, i64)> {
    sqlx::query_as(
        "SELECT t.origin, SUM(i.amount)::bigint FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id
         WHERE t.deleted_at IS NULL AND t.reversed_by_offset_id IS NULL AND t.kind = 'receivable'
           AND (t.origin_id = $1 OR t.origin_id IN (
             SELECT id FROM finance.sale_allocations WHERE sale_id = $1))
         GROUP BY t.id, t.origin ORDER BY 1, 2",
    )
    .bind(sale_id)
    .fetch_all(&pg.pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_legacy_whole_sale_keeps_its_rows_on_the_same_list_and_is_undone_through_origin_sale(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let (contract, saved) = legacy_whole_sale(&pg).await;
    let loaded = pg
        .repositories
        .sales
        .find(pg.kit.company_id, saved.id())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.remainder_items().count(), 0);
    assert_eq!(
        live_receivables(&pg, saved.id()).await,
        [("sale".to_string(), 1_200_000)]
    );

    let same = pg
        .try_split(&loaded, &[(&contract, sacks(100))], None)
        .await;

    assert_eq!(same.unwrap().version(), loaded.version());
    assert_eq!(pg.find_sale(saved.id()).await.version(), loaded.version());
    assert_eq!(
        live_receivables(&pg, saved.id()).await,
        [("sale".to_string(), 1_200_000)]
    );
    let untouched: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM finance.commissions WHERE origin = 'sale' AND status = 'earned'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(untouched, 1);

    sqlx::query("UPDATE finance.sales SET status = 'pending' WHERE id = $1")
        .bind(saved.id())
        .execute(&pool)
        .await
        .unwrap();
    let pending = pg.find_sale(saved.id()).await;
    let shrunk = pg.split(&pending, &[(&contract, sacks(60))]).await;

    let share = shrunk.allocation_of(contract.id()).unwrap().id();
    assert_eq!(
        live_receivables(&pg, saved.id()).await,
        [("sale_allocation".to_string(), 720_000)]
    );
    let mut commissions: Vec<(String, String)> = sqlx::query_as(
        "SELECT origin, status FROM finance.commissions WHERE origin <> 'fixed' ORDER BY created_at",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    commissions.sort();
    assert_eq!(
        commissions,
        [
            ("sale".to_string(), "reversed".to_string()),
            ("sale_allocation".to_string(), "earned".to_string()),
        ]
    );
    let items = pg.items(saved.id()).await;
    assert!(items.contains(&(Some(share), sacks(60), true)));
    assert!(items.contains(&(None, sacks(40), false)));
    assert_eq!(items.iter().map(|item| item.1).sum::<i64>(), sacks(100));
}

#[sqlx::test(migrations = false)]
async fn a_legacy_whole_sale_loses_its_commission_with_its_last_payment(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let (_, saved) = legacy_whole_sale(&pg).await;
    let bill = pg.receivable(TitleOrigin::Sale(saved.id())).await.unwrap();
    let payment = pay(&pg, &bill, &[5_000]).await;
    let loaded = pg.find_sale(saved.id()).await;
    let undone = reverse_ticket(&pg, loaded).await;
    assert_eq!(undone.status(), CommercialStatus::Reverted);

    reverse_payment(&pg, &payment[0]).await;

    assert_eq!(bills(&pg, &[&bill]).await, [(true, 0)]);
    let statuses: Vec<String> =
        sqlx::query_scalar("SELECT status FROM finance.commissions WHERE origin = 'sale'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(statuses, ["reversed"]);
}

#[sqlx::test(migrations = false)]
async fn the_unallocated_filter_and_the_split_never_cross_companies(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let other_company = Uuid::now_v7();

    let found = pg
        .repositories
        .sales
        .find(other_company, sale.id())
        .await
        .unwrap();
    let listed = pg
        .repositories
        .sales
        .list(
            other_company,
            &SaleFilter {
                unallocated: Some(true),
                ..SaleFilter::default()
            },
            &PageRequest::new(None, Some(100)).unwrap(),
        )
        .await
        .unwrap();
    let foreign = Actor::user(
        None,
        Uuid::now_v7(),
        other_company,
        true,
        Default::default(),
    );
    let refused = SetSaleAllocationsUseCase::new(
        pg.repositories.clone(),
        pg.kit.ports.clone(),
        pg.kit.fiscal_notes.clone(),
    )
    .handle(
        &foreign,
        SetSaleAllocationsRequest {
            id: sale.id(),
            version: sale.version(),
            allocations: vec![LineRequest {
                contract_id: contract.id(),
                quantity: sacks(10),
            }],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: false,
            correction: None,
        },
    )
    .await;

    assert!(found.is_none());
    assert!(listed.items.is_empty());
    assert!(matches!(
        refused,
        Err(shared_kernel::UseCaseError::NotFound("sale"))
    ));
    assert_eq!(pg.listed(true).await, [sale.id()]);
}

#[sqlx::test(migrations = false)]
async fn a_new_buyer_reverses_a_shares_receivable_and_creates_the_share_again_in_one_commit(
    pool: PgPool,
) {
    let pg = Pg::new(&pool).await;
    let mut contract = Contract::new(
        pg.kit.company_id,
        ContractTerms {
            kind: ContractKind::Sale,
            partner_id: pg.kit.buyer,
            product_id: pg.kit.soybean.id,
            harvest_id: pg.kit.harvest.id,
            quantity: Some(sacks(1_000)),
            agreed_value: None,
            pricing: Pricing::Fixed(12_000),
            premium: None,
            payment_modality: PaymentModality::OnDelivery,
            payment_term_days: None,
            payment_due_on: None,
            delivery_from: date("2026-01-01"),
            delivery_until: date("2026-06-30"),
            notes: None,
        },
    )
    .unwrap();
    contract
        .set_additional_buyers(vec![pg.kit.producer])
        .unwrap();
    pg.save(contract.id(), |changes| {
        changes.contracts.push(Stored::New(contract.clone()))
    })
    .await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&contract, sacks(40))]).await;
    let share = saved.allocation_of(contract.id()).unwrap().id();

    let moved = UpdateSaleUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.owner,
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: Some(pg.kit.producer),
                price_per_sack: None,
                contract_id: None,
                due_on: None,
                version: Some(saved.version()),
                confirm_end_allocations: Some(true),
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data;

    let renewed = moved.allocation_of(contract.id()).unwrap();
    assert_ne!(renewed.id(), share);
    assert_eq!(renewed.quantity(), sacks(40));
    let titles: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(
        "SELECT origin_id, partner_id, reversed_by_offset_id IS NOT NULL FROM finance.titles
         WHERE origin = 'sale_allocation' AND deleted_at IS NULL ORDER BY created_at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        titles,
        [
            (share, Some(pg.kit.buyer), true),
            (renewed.id(), Some(pg.kit.producer), false),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn a_whole_reverted_load_leaves_its_contract(pool: PgPool) {
    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::Fixed(12_000)).await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&contract, sacks(100))]).await;
    let share = saved.allocation_of(contract.id()).unwrap().id();
    let mut own = pg
        .receivable(TitleOrigin::SaleAllocation(share))
        .await
        .unwrap();
    own.settle(1, 1_000).unwrap();
    pg.save(own.id(), |changes| {
        changes.titles.push(Stored::Changed(own.clone()))
    })
    .await;
    let mut changes = Changes::default();

    let undone = undo_sale(
        &pg.repositories,
        &pg.owner,
        saved,
        asked_by(&pg.owner, ReversalReason::TicketReversed),
        &mut changes,
    )
    .await
    .unwrap();
    pg.save(sale.id(), |all| all.sales.extend(changes.sales))
        .await;

    assert_eq!(undone.sale.status(), CommercialStatus::Reverted);
    assert_eq!(pg.delivered(&contract).await, 0);
}

async fn commissions_of_sales(pool: &PgPool) -> Vec<(String, String, Option<i64>)> {
    sqlx::query_as(
        "SELECT origin, status, value FROM finance.commissions
         WHERE origin IN ('sale', 'sale_allocation') ORDER BY created_at, id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn change_brokerage(
    pg: &Pg,
    contract: &Contract,
    input: crate::application::usecases::brokerage::BrokerageInput,
) {
    use crate::application::usecases::brokerage::{self, BrokeragePatch, write_books};

    let contract = pg
        .repositories
        .contracts
        .find(pg.kit.company_id, contract.id())
        .await
        .unwrap()
        .unwrap();
    let books = brokerage::change_brokerage(
        &pg.repositories,
        &pg.kit.ports,
        &pg.owner,
        &contract,
        &BrokeragePatch::Set(input),
        None,
    )
    .await
    .unwrap();
    pg.save(contract.id(), |changes| write_books(&books, changes))
        .await;
}

fn rate(kind: &str, cents: i64) -> Option<crate::application::usecases::brokerage::RateInput> {
    use crate::application::usecases::brokerage::{RateInput, RateValueInput};

    Some(RateInput {
        kind: kind.to_string(),
        value: Some(RateValueInput::Cents(cents)),
    })
}

#[sqlx::test(migrations = false)]
async fn a_fixation_values_a_legacy_percentage_commission_kept_under_origin_sale(pool: PgPool) {
    use crate::application::usecases::fixation::register::{
        RegisterFixationRequest, RegisterFixationUseCase,
    };

    let pg = Pg::new(&pool).await;
    let contract = pg.contract(Pricing::ToBeFixed).await;
    let brokerage = Brokerage::new(
        pg.kit.company_id,
        contract.id(),
        BrokerageTerms {
            broker_id: pg.kit.broker,
            rate: CommissionRate::Percentage(50),
            due_on: Some(date("2026-06-30")),
            on_net: false,
        },
    );
    pg.save(brokerage.id(), |changes| {
        changes.brokerages.push(Stored::New(brokerage.clone()))
    })
    .await;
    let sale = pg.sale(sacks(100)).await;
    let saved = pg.split(&sale, &[(&contract, sacks(100))]).await;
    let share = saved.allocation_of(contract.id()).unwrap().id();
    sqlx::query(
        "UPDATE finance.commissions SET origin = 'sale', origin_id = $1
         WHERE origin = 'sale_allocation' AND origin_id = $2",
    )
    .bind(sale.id())
    .bind(share)
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "pending".to_string(), None)]
    );

    RegisterFixationUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.owner,
            RegisterFixationRequest {
                contract_id: contract.id(),
                quantity: sacks(100),
                price_per_sack: 12_000,
                fixed_on: date("2026-03-21"),
                retry: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "earned".to_string(), Some(6_000))]
    );
}

#[sqlx::test(migrations = false)]
async fn a_rate_change_revalues_a_legacy_commission_kept_under_origin_sale(pool: PgPool) {
    use crate::application::usecases::brokerage::BrokerageInput;

    let pg = Pg::new(&pool).await;
    let (contract, _) = legacy_whole_sale(&pg).await;
    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "earned".to_string(), Some(1_000))]
    );

    change_brokerage(
        &pg,
        &contract,
        BrokerageInput {
            rate: rate("per_sack", 20),
            ..BrokerageInput::default()
        },
    )
    .await;

    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "earned".to_string(), Some(2_000))]
    );
}

#[sqlx::test(migrations = false)]
async fn a_new_brokerage_never_earns_again_a_sale_whose_commission_is_under_origin_sale(
    pool: PgPool,
) {
    use crate::application::usecases::brokerage::BrokerageInput;
    use crate::enterprise::value_objects::title_origin::TitleOrigin as Origin;

    let pg = Pg::new(&pool).await;
    let (contract, _) = legacy_whole_sale(&pg).await;
    let first = pg
        .repositories
        .brokerages
        .of_contract(pg.kit.company_id, contract.id())
        .await
        .unwrap()
        .remove(0);
    let mut payable = pg.receivable(Origin::Brokerage(first.id())).await.unwrap();
    payable.settle(1, 1_000).unwrap();
    pg.save(payable.id(), |changes| {
        changes.titles.push(Stored::Changed(payable.clone()))
    })
    .await;
    change_brokerage(
        &pg,
        &contract,
        BrokerageInput {
            broker_id: Some(pg.kit.producer),
            rate: rate("fixed", 50_000),
            due_on: None,
            on_net: None,
            applies_to: None,
            previous_due_on: None,
        },
    )
    .await;

    change_brokerage(
        &pg,
        &contract,
        BrokerageInput {
            rate: rate("per_sack", 10),
            ..BrokerageInput::default()
        },
    )
    .await;

    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "earned".to_string(), Some(1_000))]
    );
}

async fn link_everything(pool: &PgPool) {
    let code = legacy_link_report(pool).await.unwrap().code();
    let run = link_legacy_money(pool, &code, false).await.unwrap();
    assert_eq!(run.outcome, LegacyLinking::Linked(2));
}

#[sqlx::test(migrations = false)]
async fn the_linked_commission_of_an_undone_sale_keeps_the_contract_with_a_code_of_its_own(
    pool: PgPool,
) {
    use crate::application::usecases::contract::remove::{
        RemoveContractRequest, RemoveContractUseCase,
    };

    let pg = Pg::new(&pool).await;
    let (contract, sale) = legacy_whole_sale(&pg).await;
    link_everything(&pool).await;
    sqlx::query("UPDATE finance.sales SET status = 'canceled' WHERE id = $1")
        .bind(sale.id())
        .execute(&pool)
        .await
        .unwrap();
    let commissions = rows(&pool, "commissions").await;

    let refused = RemoveContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
        .handle(
            &pg.owner,
            RemoveContractRequest {
                id: contract.id(),
                reason: Some("Digitado duas vezes".to_string()),
            },
        )
        .await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "contract_has_commission_history",
            ..
        }))
    ));
    assert_eq!(rows(&pool, "commissions").await, commissions);
}

#[sqlx::test(migrations = false)]
async fn a_change_that_would_delete_a_linked_commission_is_refused_and_writes_nothing(
    pool: PgPool,
) {
    use crate::application::usecases::brokerage::{BrokerageInput, BrokeragePatch};
    use crate::application::usecases::contract::update::{
        UpdateContractRequest, UpdateContractUseCase,
    };

    let pg = Pg::new(&pool).await;
    let (contract, _) = legacy_whole_sale(&pg).await;
    link_everything(&pool).await;
    let to_fixed = BrokerageInput {
        rate: rate("fixed", 50_000),
        ..BrokerageInput::default()
    };

    for patch in [BrokeragePatch::Remove, BrokeragePatch::Set(to_fixed)] {
        let refused = UpdateContractUseCase::new(pg.repositories.clone(), pg.kit.ports.clone())
            .handle(
                &pg.owner,
                UpdateContractRequest {
                    id: contract.id(),
                    number: None,
                    notes: None,
                    delivery_from: None,
                    delivery_until: None,
                    payment_term_days: None,
                    payment_due_on: None,
                    quantity: None,
                    agreed_value: None,
                    pricing: None,
                    price_per_sack: None,
                    premium: None,
                    payment_modality: None,
                    harvest_id: None,
                    quality_items: None,
                    brokerage: Some(patch),
                    barter_purchase_ids: None,
                    additional_buyer_ids: None,
                },
            )
            .await;

        assert!(matches!(
            refused,
            Err(UseCaseError::Domain(DomainError::Rule {
                code: "contract_in_use",
                ..
            }))
        ));
        assert_eq!(
            commissions_of_sales(&pool).await,
            [("sale".to_string(), "earned".to_string(), Some(1_000))]
        );
        let current = pg
            .repositories
            .brokerages
            .current_of(pg.kit.company_id, &[contract.id()])
            .await
            .unwrap();
        assert_eq!(current.len(), 1);
        assert_eq!(current[0].rate(), CommissionRate::PerSack(10));
    }

    change_brokerage(
        &pg,
        &contract,
        BrokerageInput {
            broker_id: Some(pg.kit.producer),
            rate: rate("per_sack", 20),
            ..BrokerageInput::default()
        },
    )
    .await;

    assert_eq!(
        commissions_of_sales(&pool).await,
        [("sale".to_string(), "earned".to_string(), Some(2_000))]
    );
}

/// Swaps the broker of a contract with a linked commission, delivers again, and answers the broker
/// of the old commission and the one of the new.
async fn brokers_after_a_swap(pg: &Pg, paid: bool) -> (Uuid, Uuid) {
    use crate::application::usecases::brokerage::BrokerageInput;

    let (contract, _) = legacy_whole_sale(pg).await;
    link_everything(&pg.pool).await;
    if paid {
        let first = pg
            .repositories
            .brokerages
            .of_contract(pg.kit.company_id, contract.id())
            .await
            .unwrap()
            .remove(0);
        let mut payable = pg
            .receivable(TitleOrigin::Brokerage(first.id()))
            .await
            .unwrap();
        payable.settle(1, 1_000).unwrap();
        pg.save(payable.id(), |changes| {
            changes.titles.push(Stored::Changed(payable.clone()))
        })
        .await;
    }
    let commission = rows(&pg.pool, "commissions").await;
    let links = rows(&pg.pool, "sale_allocation_legacy_links").await;

    change_brokerage(
        pg,
        &contract,
        BrokerageInput {
            broker_id: Some(pg.kit.producer),
            ..BrokerageInput::default()
        },
    )
    .await;

    assert_eq!(rows(&pg.pool, "commissions").await, commission);
    let next = pg.sale_at(sacks(50), Utc::now()).await;
    pg.split(&next, &[(&contract, sacks(50))]).await;
    assert_eq!(
        commissions_of_sales(&pg.pool).await.len(),
        2,
        "the old commission and the next delivery's"
    );
    assert!(rows(&pg.pool, "commissions").await.contains(&commission[0]));
    assert_eq!(rows(&pg.pool, "sale_allocation_legacy_links").await, links);
    let mut brokers = Vec::new();
    for origin in ["sale", "sale_allocation"] {
        let broker: Uuid = sqlx::query_scalar(
            "SELECT b.broker_id FROM finance.commissions c
             JOIN finance.brokerages b ON b.id = c.brokerage_id WHERE c.origin = $1",
        )
        .bind(origin)
        .fetch_one(&pg.pool)
        .await
        .unwrap();
        brokers.push(broker);
    }
    (brokers[0], brokers[1])
}

#[sqlx::test(migrations = false)]
async fn what_was_passed_on_and_the_late_load_after_it_are_the_new_brokers(pool: PgPool) {
    use crate::application::usecases::brokerage::{
        self, BrokerageInput, BrokeragePatch, Leftover, write_books,
    };
    use crate::enterprise::value_objects::broker_leftover::BrokerLeftover;

    let pg = Pg::new(&pool).await;
    let (contract, _) = legacy_whole_sale(&pg).await;
    let brokerages = async || {
        pg.repositories
            .brokerages
            .of_contract(pg.kit.company_id, contract.id())
            .await
            .unwrap()
    };
    let old = brokerages().await.remove(0);
    let mut payable = pg
        .receivable(TitleOrigin::Brokerage(old.id()))
        .await
        .unwrap();
    payable.settle(1, 400).unwrap();
    pg.save(payable.id(), |changes| {
        changes.titles.push(Stored::Changed(payable.clone()))
    })
    .await;
    let stored = pg
        .repositories
        .contracts
        .find(pg.kit.company_id, contract.id())
        .await
        .unwrap()
        .unwrap();

    let books = brokerage::change_brokerage(
        &pg.repositories,
        &pg.kit.ports,
        &pg.owner,
        &stored,
        &BrokeragePatch::Set(BrokerageInput {
            broker_id: Some(pg.kit.producer),
            ..BrokerageInput::default()
        }),
        Some(Leftover {
            keeps: 400,
            passes: Some(600),
        }),
    )
    .await
    .unwrap();
    pg.save(contract.id(), |changes| write_books(&books, changes))
        .await;
    let late = pg.sale(sacks(50)).await;
    pg.split(&late, &[(&contract, sacks(50))]).await;

    let after = brokerages().await;
    let leftovers: Vec<Option<BrokerLeftover>> = after.iter().map(Brokerage::leftover).collect();
    assert_eq!(leftovers, [Some(BrokerLeftover::Passed), None]);
    let earned: Vec<(Uuid, String, i64)> = sqlx::query_as(
        "SELECT b.broker_id, c.origin, c.value FROM finance.commissions c
         JOIN finance.brokerages b ON b.id = c.brokerage_id
         WHERE c.status = 'earned' ORDER BY c.value",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        earned,
        [
            (pg.kit.broker, "sale".to_string(), 400),
            (pg.kit.producer, "sale_allocation".to_string(), 500),
            (pg.kit.producer, "fixed".to_string(), 600),
        ]
    );
    let bill = pg
        .receivable(TitleOrigin::Brokerage(after[1].id()))
        .await
        .unwrap();
    assert_eq!(bill.amount(), 1_100);
}

#[sqlx::test(migrations = false)]
async fn a_new_broker_takes_over_an_unpaid_linked_commission_as_it_is(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let brokers = brokers_after_a_swap(&pg, false).await;

    assert_eq!(brokers, (pg.kit.producer, pg.kit.producer));
}

#[sqlx::test(migrations = false)]
async fn a_new_broker_leaves_a_paid_linked_commission_with_the_old_one(pool: PgPool) {
    let pg = Pg::new(&pool).await;

    let brokers = brokers_after_a_swap(&pg, true).await;

    assert_eq!(brokers, (pg.kit.broker, pg.kit.producer));
    let paid: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT t.partner_id, i.settled FROM finance.titles t
         JOIN finance.installments i ON i.title_id = t.id
         WHERE t.origin = 'brokerage' AND i.settled > 0",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(paid, [(pg.kit.broker, 1_000)]);
}
