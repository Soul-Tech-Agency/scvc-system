use shared_kernel::idempotency::RequestKey;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::close::{CloseContractRequest, CloseContractUseCase};
use super::figures::{ContractFigures, view};
use super::register::{RegisterContractRequest, RegisterContractResponse, RegisterContractUseCase};
use super::tolerate::{TolerateContractRequest, TolerateContractUseCase};
use super::update::{UpdateContractRequest, UpdateContractResponse, UpdateContractUseCase};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::purchase::ContractInput;
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::contract_link::ContractLink;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;

const VALUE: i64 = 10_000_000;

fn sale(kit: &Kit) -> RegisterContractRequest {
    RegisterContractRequest {
        retry: None,
        kind: "sale".to_string(),
        number: None,
        partner_id: kit.buyer,
        product_id: kit.soybean.id,
        harvest_id: Some(kit.harvest.id),
        quantity: None,
        agreed_value: Some(VALUE),
        pricing: "fixed".to_string(),
        price_per_sack: Some(11_800),
        premium: None,
        payment_modality: "on_delivery".to_string(),
        payment_term_days: None,
        payment_due_on: None,
        delivery_from: date("2026-02-01"),
        delivery_until: date("2026-04-30"),
        notes: None,
        quality_items: None,
        brokerage: None,
        barter_purchase_ids: None,
        additional_buyer_ids: None,
    }
}

fn sale_at_the_lousa(kit: &Kit) -> RegisterContractRequest {
    RegisterContractRequest {
        pricing: "board_price".to_string(),
        price_per_sack: None,
        ..sale(kit)
    }
}

fn purchase_at_the_lousa(kit: &Kit) -> RegisterContractRequest {
    RegisterContractRequest {
        kind: "purchase".to_string(),
        partner_id: kit.producer,
        pricing: "to_be_fixed".to_string(),
        price_per_sack: None,
        ..sale(kit)
    }
}

fn patch(id: Uuid) -> UpdateContractRequest {
    UpdateContractRequest {
        id,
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
        brokerage: None,
        barter_purchase_ids: None,
        additional_buyer_ids: None,
    }
}

fn value(id: Uuid, agreed_value: i64) -> UpdateContractRequest {
    UpdateContractRequest {
        agreed_value: Some(agreed_value),
        ..patch(id)
    }
}

fn code_of<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result.err() {
        Some(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Some(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Some(UseCaseError::NotFound(what)) => what,
        Some(UseCaseError::Forbidden(permission)) => permission,
        Some(_) => "another error",
        None => "accepted",
    }
}

async fn register(
    kit: &Kit,
    request: RegisterContractRequest,
) -> Result<RegisterContractResponse, UseCaseError> {
    RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
}

async fn update(
    kit: &Kit,
    request: UpdateContractRequest,
) -> Result<UpdateContractResponse, UseCaseError> {
    UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), request)
        .await
}

fn by_quantity(kit: &Kit, kind: ContractKind) -> Contract {
    kit.contract(
        kind,
        500,
        Pricing::Fixed(11_800),
        PaymentModality::OnDelivery,
        None,
        None,
    )
}

async fn figures_of(kit: &Kit, contract_id: Uuid) -> ContractFigures {
    let contract = kit
        .repositories
        .contracts
        .find(kit.company_id, contract_id)
        .await
        .unwrap()
        .unwrap();
    view(&kit.repositories, kit.company_id, contract)
        .await
        .unwrap()
        .figures
}

/// Buys 300 sc under the contract.
async fn buy(kit: &Kit, contract_id: Uuid, day: &str) -> Result<(), UseCaseError> {
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        sacks(10_000),
    );
    RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterPurchaseRequest {
                farm: false,
                retry: None,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                harvest_id: Some(kit.harvest.id),
                quantity: sacks(300),
                purchased_on: date(day),
                purchased_at: None,
                spot_price: None,
                contract: Some(ContractInput {
                    contract_id,
                    board_price_id: None,
                }),
                producer_note: None,
                withholding_tax_ids: Some(Vec::new()),
                withholding_reason: None,
                installments: None,
            },
        )
        .await
        .map(|_| ())
}

/// Sells 100 sc under the contract, R$ 11.800,00, and answers whether it passed what was agreed.
async fn deliver(kit: &Kit, contract_id: Uuid) -> Option<bool> {
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract_id),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .labels
        .contract_over_delivered(contract_id)
}

#[tokio::test]
async fn switched_off_nothing_by_value_is_registered_or_updated() {
    let kit = Kit::new();
    let contract = by_quantity(&kit, ContractKind::Sale);
    let registering = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .without_by_value();
    let updating =
        UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone()).without_by_value();

    for request in [
        sale(&kit),
        sale_at_the_lousa(&kit),
        purchase_at_the_lousa(&kit),
        RegisterContractRequest {
            quantity: Some(sacks(500)),
            ..sale(&kit)
        },
    ] {
        assert_eq!(
            code_of(registering.handle(&kit.owner(), request).await),
            "contract_by_value_unavailable"
        );
    }
    assert_eq!(
        code_of(
            updating
                .handle(&kit.owner(), value(contract.id(), VALUE))
                .await
        ),
        "contract_by_value_unavailable"
    );
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn registers_each_mode_and_the_adicional_starts_at_zero() {
    let kit = Kit::new();
    for (request, pricing, premium) in [
        (sale(&kit), Pricing::Fixed(11_800), None),
        (sale_at_the_lousa(&kit), Pricing::BoardPrice, Some(0)),
        (
            RegisterContractRequest {
                premium: Some(200),
                ..sale_at_the_lousa(&kit)
            },
            Pricing::BoardPrice,
            Some(200),
        ),
        (purchase_at_the_lousa(&kit), Pricing::ToBeFixed, Some(0)),
    ] {
        let view = register(&kit, request).await.unwrap().data;

        assert_eq!(view.contract.quantity(), None);
        assert_eq!(view.contract.agreed_value(), Some(VALUE));
        assert_eq!(view.contract.pricing(), pricing);
        assert_eq!(view.contract.premium(), premium);
        assert_eq!((view.figures.missing, view.figures.uncovered), (None, None));
    }
    let action = &kit.store.actions()[0];
    assert_eq!(action.action, "finance.contract.register");
    let after = action.after.as_ref().unwrap();
    assert_eq!(after["agreed_value"], VALUE);
    assert!(after["quantity"].is_null());
}

#[tokio::test]
async fn a_contract_has_exactly_one_of_quantity_and_value() {
    let kit = Kit::new();
    for (quantity, agreed_value) in [
        (None, None),
        (Some(sacks(500)), Some(VALUE)),
        (None, Some(0)),
        (None, Some(-1)),
        (None, Some(i64::MAX)),
    ] {
        let request = RegisterContractRequest {
            quantity,
            agreed_value,
            ..sale(&kit)
        };
        assert_eq!(code_of(register(&kit, request).await), "agreed_value");
    }
    let contract = by_quantity(&kit, ContractKind::Sale);
    let both = UpdateContractRequest {
        quantity: Some(sacks(500)),
        ..value(contract.id(), VALUE)
    };
    assert_eq!(code_of(update(&kit, both).await), "agreed_value");
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_mode_decides_the_price_the_adicional_and_the_payment() {
    let kit = Kit::new();
    for (request, field) in [
        (
            RegisterContractRequest {
                price_per_sack: None,
                ..sale(&kit)
            },
            "price_per_sack",
        ),
        (
            RegisterContractRequest {
                price_per_sack: Some(11_800),
                ..sale_at_the_lousa(&kit)
            },
            "pricing",
        ),
        (
            RegisterContractRequest {
                premium: Some(-1),
                ..sale_at_the_lousa(&kit)
            },
            "premium",
        ),
        (
            RegisterContractRequest {
                premium: Some(200),
                ..sale(&kit)
            },
            "premium",
        ),
        (
            RegisterContractRequest {
                pricing: "to_be_fixed".to_string(),
                ..sale_at_the_lousa(&kit)
            },
            "pricing",
        ),
        (
            RegisterContractRequest {
                pricing: "board_price".to_string(),
                ..purchase_at_the_lousa(&kit)
            },
            "pricing",
        ),
        (
            RegisterContractRequest {
                payment_modality: "on_fixation".to_string(),
                ..sale_at_the_lousa(&kit)
            },
            "payment_modality",
        ),
        (
            RegisterContractRequest {
                quantity: Some(sacks(500)),
                agreed_value: None,
                ..sale_at_the_lousa(&kit)
            },
            "pricing",
        ),
    ] {
        assert_eq!(code_of(register(&kit, request).await), field);
    }
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn a_contract_by_value_takes_no_barter_and_several_buyers_only_at_a_fixed_price() {
    let kit = Kit::new();
    let barter = RegisterContractRequest {
        barter_purchase_ids: Some(vec![Uuid::now_v7()]),
        ..sale(&kit)
    };
    let at_the_lousa = RegisterContractRequest {
        additional_buyer_ids: Some(vec![kit.supplier]),
        ..sale_at_the_lousa(&kit)
    };
    assert_eq!(code_of(register(&kit, barter).await), "barter");
    assert_eq!(
        code_of(register(&kit, at_the_lousa).await),
        "additional_buyer_ids"
    );

    let fixed = RegisterContractRequest {
        additional_buyer_ids: Some(vec![kit.supplier]),
        ..sale(&kit)
    };
    let contract = register(&kit, fixed).await.unwrap().data.contract;
    assert_eq!(contract.additional_buyer_ids(), [kit.supplier]);

    let to_the_lousa = UpdateContractRequest {
        pricing: Some("board_price".to_string()),
        ..patch(contract.id())
    };
    assert_eq!(code_of(update(&kit, to_the_lousa).await), "pricing");
}

#[tokio::test]
async fn before_any_load_the_agreement_and_the_mode_change_both_ways() {
    let kit = Kit::new();
    let id = by_quantity(&kit, ContractKind::Sale).id();

    let at_the_lousa = UpdateContractRequest {
        pricing: Some("board_price".to_string()),
        premium: Some(Some(150)),
        ..value(id, VALUE)
    };
    let contract = update(&kit, at_the_lousa).await.unwrap().data.contract;
    assert_eq!(contract.quantity(), None);
    assert_eq!(contract.agreed_value(), Some(VALUE));
    assert_eq!(contract.pricing(), Pricing::BoardPrice);
    assert_eq!(contract.premium(), Some(150));

    let by_sacks = UpdateContractRequest {
        quantity: Some(sacks(300)),
        pricing: Some("fixed".to_string()),
        price_per_sack: Some(Some(12_000)),
        premium: Some(None),
        ..patch(id)
    };
    let contract = update(&kit, by_sacks).await.unwrap().data.contract;
    assert_eq!(contract.quantity(), Some(sacks(300)));
    assert_eq!(contract.agreed_value(), None);
    assert_eq!(contract.pricing(), Pricing::Fixed(12_000));

    let action = &kit.store.actions()[1];
    assert_eq!(action.before.as_ref().unwrap()["agreed_value"], VALUE);
    assert!(action.after.as_ref().unwrap()["agreed_value"].is_null());
}

#[tokio::test]
async fn between_quantity_and_value_the_tolerated_difference_is_taken_off() {
    let kit = Kit::new();
    let id = by_quantity(&kit, ContractKind::Sale).id();
    let tolerate = async || {
        TolerateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                TolerateContractRequest {
                    id,
                    tolerated: true,
                },
            )
            .await
            .unwrap();
    };

    tolerate().await;
    let by_value = update(&kit, value(id, VALUE)).await.unwrap().data;
    assert!(by_value.tolerated.is_none());
    assert!(kit.store.state().tolerances.is_empty());
    let record = kit.store.actions().pop().unwrap();
    assert!(record.before.unwrap()["tolerated_at"].is_string());
    assert!(record.after.unwrap()["tolerated_at"].is_null());

    tolerate().await;
    let less = update(&kit, value(id, VALUE / 2)).await.unwrap().data;
    assert!(less.tolerated.is_some());

    let by_sacks = UpdateContractRequest {
        quantity: Some(sacks(50)),
        ..patch(id)
    };
    let by_sacks = update(&kit, by_sacks).await.unwrap().data;
    assert!(by_sacks.tolerated.is_none());
    assert!(kit.store.state().tolerances.is_empty());
}

#[tokio::test]
async fn after_a_load_only_the_value_changes_and_never_below_what_was_delivered() {
    let kit = Kit::new();
    let id = register(&kit, sale(&kit)).await.unwrap().data.contract.id();
    deliver(&kit, id).await;
    let commits = kit.store.commits();

    for request in [
        UpdateContractRequest {
            quantity: Some(sacks(500)),
            ..patch(id)
        },
        UpdateContractRequest {
            quantity: Some(sacks(1)),
            ..patch(id)
        },
        UpdateContractRequest {
            pricing: Some("board_price".to_string()),
            ..patch(id)
        },
        UpdateContractRequest {
            price_per_sack: Some(Some(12_000)),
            ..patch(id)
        },
    ] {
        assert_eq!(code_of(update(&kit, request).await), "contract_in_use");
    }
    assert_eq!(
        code_of(update(&kit, value(id, 1_179_999)).await),
        "contract_quantity_below_used"
    );
    assert_eq!(kit.store.commits(), commits);

    let contract = update(&kit, value(id, 1_180_000))
        .await
        .unwrap()
        .data
        .contract;
    assert_eq!(contract.agreed_value(), Some(1_180_000));
}

/// A contract by value whose only load was reversed, with its account kept or not.
async fn with_a_reversed_load(kit: &Kit, title_kept: bool) -> Uuid {
    let id = register(kit, sale(kit)).await.unwrap().data.contract.id();
    deliver(kit, id).await;
    kit.store.seed(|state| state.sales[0].undo(title_kept));
    id
}

#[tokio::test]
async fn a_reversed_load_counts_in_no_figure() {
    for title_kept in [true, false] {
        let kit = Kit::new();
        let id = with_a_reversed_load(&kit, title_kept).await;

        let figures = figures_of(&kit, id).await;

        assert_eq!(figures.delivered, 0);
        assert_eq!(figures.delivered_value, Some(0));
        assert_eq!(figures.missing_value, Some(VALUE));
        let contract = update(&kit, value(id, 1)).await.unwrap().data.contract;
        assert_eq!(contract.agreed_value(), Some(1));
    }
}

#[tokio::test]
async fn a_reverted_load_frees_the_mode() {
    let kit = Kit::new();
    let id = with_a_reversed_load(&kit, true).await;
    let to_the_lousa = UpdateContractRequest {
        pricing: Some("board_price".to_string()),
        ..patch(id)
    };

    let contract = update(&kit, to_the_lousa).await.unwrap().data.contract;

    assert_eq!(contract.pricing(), Pricing::BoardPrice);
}

#[tokio::test]
async fn a_canceled_load_frees_the_mode() {
    let kit = Kit::new();
    let id = with_a_reversed_load(&kit, false).await;
    let to_the_lousa = UpdateContractRequest {
        pricing: Some("board_price".to_string()),
        ..patch(id)
    };

    let contract = update(&kit, to_the_lousa).await.unwrap().data.contract;

    assert_eq!(contract.pricing(), Pricing::BoardPrice);
}

#[tokio::test]
async fn a_reversed_load_leaves_a_contract_by_quantity() {
    let kit = Kit::new();
    let contract = by_quantity(&kit, ContractKind::Sale);
    deliver(&kit, contract.id()).await;
    kit.store.seed(|state| state.sales[0].undo(true));

    let figures = figures_of(&kit, contract.id()).await;

    assert_eq!(figures.delivered, 0);
    assert_eq!(figures.missing, Some(sacks(500)));
    assert_eq!(
        (figures.delivered_value, figures.missing_value),
        (None, None)
    );
}

#[tokio::test]
async fn purchases_at_the_lousa_take_the_last_one_of_the_company_and_each_makes_its_account() {
    let kit = Kit::new();
    let request = RegisterContractRequest {
        premium: Some(200),
        ..purchase_at_the_lousa(&kit)
    };
    let id = register(&kit, request).await.unwrap().data.contract.id();
    assert!(kit.store.titles().is_empty());
    kit.board_price(kit.soybean.id, "2026-03-10T11:00:00Z", 12_000);
    kit.board_price_of(
        Uuid::now_v7(),
        kit.soybean.id,
        "2026-03-20T11:00:00Z",
        99_000,
    );

    for (day, loaded, left) in [
        ("2026-03-10", 3_660_000, 6_340_000),
        ("2026-03-12", 7_320_000, 2_680_000),
        ("2026-03-11", 11_130_000, 0),
    ] {
        if left == 0 {
            kit.board_price(kit.soybean.id, "2026-03-12T11:00:00Z", 12_500);
        }
        buy(&kit, id, day).await.unwrap();
        let figures = figures_of(&kit, id).await;
        assert_eq!(figures.delivered_value, Some(loaded));
        assert_eq!(figures.missing_value, Some(left));
        assert_eq!(figures.complete, left == 0);
        assert_eq!(figures.over_delivered, left == 0);
    }
    kit.board_price(kit.soybean.id, "2026-03-10T12:00:00Z", 99_000);

    let figures = figures_of(&kit, id).await;
    assert_eq!(figures.delivered, sacks(900));
    assert_eq!(figures.delivered_value, Some(11_130_000));
    let mut accounts: Vec<i64> = kit
        .store
        .titles()
        .iter()
        .map(|title| title.amount())
        .collect();
    accounts.sort_unstable();
    assert_eq!(accounts, [3_660_000, 3_660_000, 3_810_000]);
}

#[tokio::test]
async fn a_purchase_at_the_lousa_without_one_in_effect_is_refused() {
    let kit = Kit::new();
    let id = register(&kit, purchase_at_the_lousa(&kit))
        .await
        .unwrap()
        .data
        .contract
        .id();

    assert!(buy(&kit, id, "2026-03-10").await.is_err());
    assert!(kit.store.titles().is_empty());
}

#[tokio::test]
async fn a_fixed_price_ignores_the_lousa_and_the_load_that_passes_the_value_enters_whole() {
    let kit = Kit::new();
    kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", 12_500);
    let request = RegisterContractRequest {
        agreed_value: Some(2_360_000),
        ..sale(&kit)
    };
    let id = register(&kit, request).await.unwrap().data.contract.id();
    let state = |figures: ContractFigures| {
        (
            figures.delivered_value,
            figures.missing_value,
            figures.complete,
            figures.over_delivered,
        )
    };

    assert_eq!(deliver(&kit, id).await, Some(false));
    assert_eq!(
        state(figures_of(&kit, id).await),
        (Some(1_180_000), Some(1_180_000), false, false)
    );
    assert_eq!(deliver(&kit, id).await, Some(false));
    assert_eq!(
        state(figures_of(&kit, id).await),
        (Some(2_360_000), Some(0), true, false)
    );
    assert_eq!(deliver(&kit, id).await, Some(true));
    assert_eq!(
        state(figures_of(&kit, id).await),
        (Some(3_540_000), Some(0), true, true)
    );
    assert_eq!(kit.store.titles().len(), 3);
}

#[tokio::test]
async fn closing_short_keeps_what_was_left_in_reais_and_makes_no_account() {
    let kit = Kit::new();
    let id = register(&kit, sale(&kit)).await.unwrap().data.contract.id();
    deliver(&kit, id).await;

    let closed = CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), CloseContractRequest { id, charge: None })
        .await
        .unwrap()
        .data;

    assert!(!closed.contract.is_open());
    assert_eq!(closed.figures.missing_value, Some(VALUE - 1_180_000));
    assert_eq!(closed.figures.missing, None);
    assert_eq!(kit.store.titles().len(), 1);
}

#[tokio::test]
async fn a_contract_by_quantity_with_a_load_never_becomes_one_by_value() {
    let kit = Kit::new();
    let contract = by_quantity(&kit, ContractKind::Sale);
    deliver(&kit, contract.id()).await;

    assert_eq!(
        code_of(update(&kit, value(contract.id(), VALUE)).await),
        "contract_in_use"
    );
}

#[tokio::test]
async fn a_linked_contract_keeps_its_quantity() {
    let kit = Kit::new();
    let sold = by_quantity(&kit, ContractKind::Sale);
    let bought = by_quantity(&kit, ContractKind::Purchase);
    let link = ContractLink::new(kit.company_id, sold.id(), bought.id(), sacks(1)).unwrap();
    kit.store.seed(|state| state.links.push(link));

    for contract in [&sold, &bought] {
        assert_eq!(
            code_of(update(&kit, value(contract.id(), VALUE)).await),
            "contract_linked"
        );
    }
}

#[tokio::test]
async fn the_value_of_a_closed_contract_does_not_change() {
    let kit = Kit::new();
    let mut contract = register(&kit, sale(&kit)).await.unwrap().data.contract;
    contract.close();
    kit.store
        .seed(|state| state.contracts = vec![contract.clone()]);

    assert_eq!(
        code_of(update(&kit, value(contract.id(), VALUE + 1)).await),
        "contract_closed"
    );
}

#[tokio::test]
async fn the_permission_and_the_company_are_checked() {
    let kit = Kit::new();
    let foreign = kit.contract_of_another_company(ContractKind::Sale, None);
    kit.store
        .seed(|state| state.contracts.push(foreign.clone()));
    let registering = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let updating = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let reader = kit.member(&["contract:read"]);

    assert_eq!(
        code_of(registering.handle(&reader, sale(&kit)).await),
        "contract:create"
    );
    assert_eq!(
        code_of(updating.handle(&reader, value(foreign.id(), VALUE)).await),
        "contract:update"
    );
    assert_eq!(
        code_of(update(&kit, value(foreign.id(), VALUE)).await),
        "contract"
    );
    assert_eq!(kit.store.commits(), 0);
}

#[tokio::test]
async fn the_same_request_sent_twice_registers_one_contract() {
    let kit = Kit::new();
    let retry = RequestKey {
        key: Uuid::now_v7(),
        request_hash: "contrato por valor".to_string(),
    };
    let request = || RegisterContractRequest {
        retry: Some(retry.clone()),
        ..sale(&kit)
    };

    let owner = kit.owner();
    let registering = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

    let first = registering.handle(&owner, request()).await.unwrap();
    let second = registering.handle(&owner, request()).await.unwrap();

    assert!(!first.replayed && second.replayed);
    assert_eq!(first.data.contract.id(), second.data.contract.id());
    assert_eq!(second.data.contract.agreed_value(), Some(VALUE));
    assert_eq!(kit.store.state().contracts.len(), 1);
}
