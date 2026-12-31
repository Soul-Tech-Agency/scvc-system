use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::price_waiting::{AT_MOST, PriceWaitingLoadsRequest, PriceWaitingLoadsUseCase};
use super::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::repositories::fakes::{FakeFinance, State};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored, UnitOfWork};
use crate::application::usecases::Repositories;
use crate::application::usecases::board_price::register::{
    RegisterBoardPriceRequest, RegisterBoardPriceUseCase,
};
use crate::application::usecases::board_price::remove::{
    RemoveBoardPriceRequest, RemoveBoardPriceUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, moment};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

/// A sale contract of R$ 100.000,00 at the lousa plus R$ 2,00, due 30 days after each load.
fn at_the_lousa(kit: &Kit) -> Contract {
    let contract = kit
        .contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(6_500),
            PaymentModality::Term,
            Some(30),
            None,
        )
        .by_value(10_000_000)
        .at_board_price(200);
    kit.store
        .seed(|state| state.contracts = vec![contract.clone()]);
    contract
}

async fn allocate(
    repositories: &Repositories,
    kit: &Kit,
    sale: &Sale,
    contract: &Contract,
) -> Sale {
    UpdateSaleUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["sale:update"]),
            UpdateSaleRequest {
                id: sale.id(),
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
        .data
}

/// 100 sc sold under the contract.
async fn load(kit: &Kit, contract: &Contract, occurred_at: &str) -> Sale {
    let sale = kit.sale(kit.buyer, 100, occurred_at);
    allocate(&kit.repositories, kit, &sale, contract).await
}

/// A load that waits although nothing prices it any more, as a version that didn't know how left.
fn left_waiting(kit: &Kit, contract: &Contract, occurred_at: &str) -> Sale {
    let mut sale = kit.sale(kit.buyer, 100, occurred_at);
    sale.allocate_to_be_fixed(contract.id(), None).unwrap();
    kit.store_sale(&sale);
    sale
}

async fn post(repositories: &Repositories, kit: &Kit, effective_at: &str, price: i64) {
    RegisterBoardPriceUseCase::new(repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["board_price:create"]),
            RegisterBoardPriceRequest {
                product_id: kit.soybean.id,
                effective_at: Some(moment(effective_at)),
                price_per_sack: price,
            },
        )
        .await
        .unwrap();
}

fn price_of(kit: &Kit, id: Uuid) -> Option<i64> {
    let state = kit.store.state();
    let sale = state.sales.iter().find(|sale| sale.id() == id).unwrap();
    sale.items()[0].price_per_sack()
}

type Rival = Box<dyn FnOnce(&mut State) + Send>;

/// Lets something else be saved right before the first commit goes through.
struct RacingUnitOfWork {
    store: Arc<FakeFinance>,
    rival: Mutex<Option<Rival>>,
}

#[async_trait]
impl UnitOfWork for RacingUnitOfWork {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let rival = self.rival.lock().unwrap().take();
        if let Some(rival) = rival {
            self.store.seed(rival);
        }
        UnitOfWork::commit(self.store.as_ref(), changes).await
    }
}

fn racing(kit: &Kit, rival: impl FnOnce(&mut State) + Send + 'static) -> Repositories {
    Repositories {
        unit_of_work: Arc::new(RacingUnitOfWork {
            store: kit.store.clone(),
            rival: Mutex::new(Some(Box::new(rival))),
        }),
        ..kit.repositories.clone()
    }
}

/// Refuses once, as a concurrent load of the same contract would, the commit that has the sale.
struct RefusingUnitOfWork {
    store: Arc<FakeFinance>,
    refused: Mutex<Option<Uuid>>,
}

#[async_trait]
impl UnitOfWork for RefusingUnitOfWork {
    async fn commit(&self, changes: Changes) -> Result<bool, RepositoryError> {
        let refused = *self.refused.lock().unwrap();
        let has_it = changes
            .sales
            .iter()
            .any(|sale| matches!(sale, Stored::Changed(sale) if Some(sale.id()) == refused));
        if has_it {
            *self.refused.lock().unwrap() = None;
            return Err(RepositoryError::Conflict("contract".to_string()));
        }
        UnitOfWork::commit(self.store.as_ref(), changes).await
    }
}

#[tokio::test]
async fn a_load_of_a_closed_month_waits_and_is_priced_after_the_reopen() {
    for (closed, of) in [("2026-03-01", "the load"), ("2026-04-01", "its bill")] {
        let kit = Kit::new();
        let contract = at_the_lousa(&kit);
        kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", 6_000);
        let waiting = left_waiting(&kit, &contract, "2026-03-10T15:00:00Z");
        kit.store.close_month(kit.company_id, date(closed));
        let usecase = PriceWaitingLoadsUseCase::new(kit.repositories.clone(), kit.ports.clone());
        let system = Actor::system(None, kit.company_id);

        let priced = usecase
            .handle(&system, PriceWaitingLoadsRequest)
            .await
            .unwrap();

        assert_eq!(priced.data, 0, "{of}");
        assert_eq!(kit.store.state().sales, [waiting]);

        kit.store.seed(|state| state.month_closes.clear());
        let priced = usecase
            .handle(&system, PriceWaitingLoadsRequest)
            .await
            .unwrap();

        assert_eq!(priced.data, 1, "{of}");
    }
}

#[tokio::test]
async fn each_load_takes_the_lousa_of_its_moment_plus_the_adicional() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let morning = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    let afternoon = kit.board_price(kit.soybean.id, "2026-03-10T17:00:00Z", 12_300);
    let later = kit.board_price(kit.soybean.id, "2026-03-12T11:00:00Z", 12_500);

    for (occurred_at, lousa, price) in [
        ("2026-03-10T15:00:00Z", &morning, 12_200),
        ("2026-03-10T18:00:00Z", &afternoon, 12_500),
        ("2026-03-11T15:00:00Z", &afternoon, 12_500),
        ("2026-03-12T15:00:00Z", &later, 12_700),
    ] {
        let sale = load(&kit, &contract, occurred_at).await;
        assert_eq!(sale.status(), CommercialStatus::Priced);
        assert_eq!(sale.items()[0].price_per_sack(), Some(price));
        assert_eq!(sale.items()[0].board_price_id(), Some(lousa.id()));
        assert_eq!(sale.value(), Some(price * 100));
    }

    let titles = kit.store.titles();
    assert_eq!(titles.len(), 4);
    let first = titles
        .iter()
        .find(|title| title.amount() == 1_220_000)
        .unwrap();
    assert_eq!(first.installments()[0].due_on(), date("2026-04-09"));
}

#[tokio::test]
async fn without_a_lousa_the_load_waits_and_the_one_of_its_moment_prices_it() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    kit.brokerage(
        &contract,
        CommissionRate::Percentage(50),
        Some("2026-05-10"),
    );
    let sale = load(&kit, &contract, "2026-03-10T15:00:00Z").await;
    assert_eq!(sale.status(), CommercialStatus::Pending);
    assert_eq!(sale.contract_id(), Some(contract.id()));

    post(&kit.repositories, &kit, "2026-03-11T11:00:00Z", 12_500).await;
    assert_eq!(price_of(&kit, sale.id()), None);
    assert!(kit.store.titles().is_empty());

    post(&kit.repositories, &kit, "2026-03-09T11:00:00Z", 12_000).await;
    assert_eq!(price_of(&kit, sale.id()), Some(12_200));
    let receivables: Vec<i64> = kit
        .store
        .titles()
        .iter()
        .filter(|title| title.partner_id() == Some(kit.buyer))
        .map(|title| title.amount())
        .collect();
    assert_eq!(receivables, [1_220_000]);
    let commissions = kit.commissions();
    assert_eq!(commissions.len(), 1);
    assert!(!commissions[0].is_pending());
    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.sale.price")
        .unwrap();
    assert!(action.subject_ids.contains(&kit.buyer));
    assert!(action.subject_ids.contains(&kit.broker));
}

#[tokio::test]
async fn a_load_that_collides_stops_neither_the_lousa_nor_the_others_and_is_tried_again() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let collides = load(&kit, &contract, "2026-03-10T15:00:00Z").await;
    let other = load(&kit, &contract, "2026-03-10T16:00:00Z").await;
    let repositories = Repositories {
        unit_of_work: Arc::new(RefusingUnitOfWork {
            store: kit.store.clone(),
            refused: Mutex::new(Some(collides.id())),
        }),
        ..kit.repositories.clone()
    };

    post(&repositories, &kit, "2026-03-10T11:00:00Z", 12_000).await;

    assert_eq!(kit.store.state().board_prices.len(), 1);
    assert_eq!(price_of(&kit, collides.id()), None);
    assert_eq!(price_of(&kit, other.id()), Some(12_200));
    assert_eq!(kit.store.titles().len(), 1);

    post(&repositories, &kit, "2026-03-20T11:00:00Z", 13_000).await;

    assert_eq!(price_of(&kit, collides.id()), Some(12_200));
    assert_eq!(price_of(&kit, other.id()), Some(12_200));
    assert_eq!(kit.store.titles().len(), 2);
}

#[tokio::test]
async fn a_load_of_a_contract_closed_meanwhile_is_still_priced() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let sale = load(&kit, &contract, "2026-03-10T15:00:00Z").await;
    kit.store.seed(|state| state.contracts[0].close());

    post(&kit.repositories, &kit, "2026-03-10T11:00:00Z", 12_000).await;

    assert_eq!(price_of(&kit, sale.id()), Some(12_200));
}

#[tokio::test]
async fn a_load_left_waiting_with_a_lousa_in_effect_is_priced_by_that_one_at_the_next_entry() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    let sale = left_waiting(&kit, &contract, "2026-03-10T15:00:00Z");
    let other = left_waiting(&kit, &contract, "2026-03-10T16:00:00Z");

    post(&kit.repositories, &kit, "2026-03-20T11:00:00Z", 13_000).await;

    assert_eq!(price_of(&kit, sale.id()), Some(12_200));
    assert_eq!(price_of(&kit, other.id()), Some(12_200));
    assert_eq!(kit.store.titles().len(), 2);
}

#[tokio::test]
async fn saving_a_load_left_waiting_again_prices_it() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    let sale = left_waiting(&kit, &contract, "2026-03-10T15:00:00Z");

    let priced = allocate(&kit.repositories, &kit, &sale, &contract).await;

    assert_eq!(priced.status(), CommercialStatus::Priced);
    assert_eq!(priced.items()[0].price_per_sack(), Some(12_200));
    assert_eq!(kit.store.titles().len(), 1);
}

#[tokio::test]
async fn a_lousa_registered_while_the_load_is_saved_prices_it() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let lousa = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    kit.store.seed(|state| state.board_prices.clear());
    let repositories = racing(&kit, move |state| state.board_prices.push(lousa));

    let priced = allocate(&repositories, &kit, &sale, &contract).await;

    assert_eq!(priced.items()[0].price_per_sack(), Some(12_200));
    assert_eq!(kit.store.titles().len(), 1);
}

#[tokio::test]
async fn a_load_saved_while_the_lousa_is_registered_is_priced() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let sale = left_waiting(&kit, &contract, "2026-03-10T15:00:00Z");
    kit.store.seed(|state| state.sales.clear());
    let late = sale.clone();
    let repositories = racing(&kit, move |state| state.sales.push(late));

    post(&repositories, &kit, "2026-03-10T11:00:00Z", 12_000).await;

    assert_eq!(price_of(&kit, sale.id()), Some(12_200));
    assert_eq!(kit.store.titles().len(), 1);
}

#[tokio::test]
async fn a_lousa_used_by_a_load_is_not_removed_and_a_new_one_never_changes_the_load() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let lousa = kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    let sale = load(&kit, &contract, "2026-03-10T15:00:00Z").await;

    post(&kit.repositories, &kit, "2026-03-10T12:00:00Z", 13_000).await;

    assert_eq!(price_of(&kit, sale.id()), Some(12_200));
    assert_eq!(kit.store.titles().len(), 1);
    assert!(matches!(
        RemoveBoardPriceUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), RemoveBoardPriceRequest { id: lousa.id() })
            .await,
        Err(UseCaseError::Domain(DomainError::Rule {
            code: "board_price_in_use",
            ..
        }))
    ));
}

#[tokio::test]
async fn the_daily_pass_prices_the_late_loads_and_one_that_fails_takes_no_place() {
    let kit = Kit::new();
    let contract = at_the_lousa(&kit);
    let too_early = left_waiting(&kit, &contract, "2026-03-09T15:00:00Z");
    kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    let fails = left_waiting(&kit, &contract, "2026-03-10T12:00:00Z");
    let last = left_waiting(&kit, &contract, "2026-03-12T15:00:00Z");
    for _ in 0..AT_MOST {
        left_waiting(&kit, &contract, "2026-03-11T15:00:00Z");
    }
    let repositories = Repositories {
        unit_of_work: Arc::new(RefusingUnitOfWork {
            store: kit.store.clone(),
            refused: Mutex::new(Some(fails.id())),
        }),
        ..kit.repositories.clone()
    };
    let pass = PriceWaitingLoadsUseCase::new(repositories, kit.ports.clone());
    let system = Actor::system(None, Uuid::nil());

    let first = pass
        .handle(&system, PriceWaitingLoadsRequest)
        .await
        .unwrap();

    assert_eq!(first.data, AT_MOST);
    assert_eq!(price_of(&kit, fails.id()), None);
    assert_eq!(price_of(&kit, last.id()), None);

    let second = pass
        .handle(&system, PriceWaitingLoadsRequest)
        .await
        .unwrap();

    assert_eq!(second.data, 2);
    assert_eq!(price_of(&kit, fails.id()), Some(12_200));
    assert_eq!(price_of(&kit, last.id()), Some(12_200));
    assert_eq!(price_of(&kit, too_early.id()), None);
}

#[tokio::test]
async fn only_the_system_runs_the_daily_pass() {
    let kit = Kit::new();

    let refused = PriceWaitingLoadsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), PriceWaitingLoadsRequest)
        .await;

    assert!(matches!(refused, Err(UseCaseError::Forbidden("system"))));
}
