use shared_kernel::{DomainError, PageRequest, UseCaseError};
use uuid::Uuid;

use super::close::{CloseContractRequest, CloseContractUseCase};
use super::get::{GetContractRequest, GetContractUseCase};
use super::list::{ListContractsRequest, ListContractsUseCase};
use super::notices::ContractNoticesUseCase;
use super::register::{RegisterContractRequest, RegisterContractUseCase};
use super::remove::{RemoveContractRequest, RemoveContractUseCase};
use super::reopen::{ReopenContractRequest, ReopenContractUseCase};
use super::restore::{RestoreContractRequest, RestoreContractUseCase};
use super::tolerate::{
    SetTolerancePercentRequest, SetTolerancePercentUseCase, TolerateContractRequest,
    TolerateContractUseCase,
};
use super::update::{UpdateContractRequest, UpdateContractUseCase};
use crate::application::repositories::traits::contract_repository::ContractFilter;
use crate::application::usecases::brokerage::{BrokerageInput, BrokeragePatch};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::forget_encontro_reasons::ForgetEncontroReasonsUseCase;
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn sale_request(kit: &Kit, buyers: Option<Vec<Uuid>>) -> RegisterContractRequest {
    RegisterContractRequest {
        retry: None,
        kind: "sale".to_string(),
        number: None,
        partner_id: kit.buyer,
        product_id: kit.soybean.id,
        harvest_id: Some(kit.harvest.id),
        quantity: Some(sacks(500)),
        agreed_value: None,
        pricing: "fixed".to_string(),
        price_per_sack: Some(12_000),
        premium: None,
        payment_modality: "term".to_string(),
        payment_term_days: Some(30),
        payment_due_on: None,
        delivery_from: date("2026-02-01"),
        delivery_until: date("2026-04-30"),
        notes: None,
        quality_items: Some(Vec::new()),
        brokerage: None,
        barter_purchase_ids: None,
        additional_buyer_ids: buyers,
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

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

fn with_buyers(kit: &Kit, buyers: &[Uuid]) -> Contract {
    let mut contract = kit.contract(
        ContractKind::Sale,
        500,
        Pricing::Fixed(12_000),
        PaymentModality::OnDelivery,
        None,
        None,
    );
    contract.set_additional_buyers(buyers.to_vec()).unwrap();
    kit.store.seed(|state| {
        state
            .contracts
            .retain(|stored| stored.id() != contract.id());
        state.contracts.push(contract.clone());
    });
    contract
}

fn code_of<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Err(UseCaseError::NotFound(what)) => what,
        Err(other) => panic!("unexpected error {other:?}"),
        Ok(_) => panic!("expected an error"),
    }
}

#[tokio::test]
async fn registers_a_sale_contract_with_additional_buyers_and_audits_them() {
    let kit = Kit::new();
    kit.partners
        .set_document(kit.company_id, kit.supplier, "11222333000181");

    let response = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["contract:create", "partner:read"]),
            sale_request(&kit, Some(vec![kit.carrier, kit.supplier])),
        )
        .await
        .unwrap();

    let contract = &response.data.contract;
    assert_eq!(
        contract.additional_buyer_ids(),
        sorted(vec![kit.carrier, kit.supplier]).as_slice()
    );
    assert_eq!(
        kit.store.state().contracts[0].additional_buyer_ids(),
        contract.additional_buyer_ids()
    );
    assert!(response.labels.partner(kit.supplier).is_some());
    assert!(response.labels.partner(kit.carrier).is_some());
    assert_eq!(
        response.labels.document(kit.supplier),
        Some("11222333000181")
    );
    let action = kit
        .store
        .actions()
        .into_iter()
        .find(|action| action.action == "finance.contract.register")
        .unwrap();
    let after = action.after.unwrap();
    assert_eq!(
        after["additional_buyer_ids"],
        serde_json::json!(contract.additional_buyer_ids())
    );
    for subject in [kit.buyer, kit.carrier, kit.supplier] {
        assert!(action.subject_ids.contains(&subject));
    }
    assert!(
        !action
            .personal_fields
            .iter()
            .any(|path| path.contains("buyer"))
    );
}

/// The broker's row goes with the contract removed, and the history still names him.
#[tokio::test]
async fn closing_reopening_removing_and_bringing_back_name_every_buyer_and_the_broker() {
    let kit = Kit::new();
    let owner = kit.owner();
    let contract = with_buyers(&kit, &[kit.supplier]);
    kit.brokerage(&contract, CommissionRate::PerSack(10), None);
    let id = contract.id();
    let (repositories, ports) = (&kit.repositories, &kit.ports);
    let reason = "Digitado duas vezes".to_string();

    CloseContractUseCase::new(repositories.clone(), ports.clone())
        .handle(&owner, CloseContractRequest { id, charge: None })
        .await
        .unwrap();
    ReopenContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            ReopenContractRequest {
                id,
                reason: reason.clone(),
            },
        )
        .await
        .unwrap();
    let removed = RemoveContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            RemoveContractRequest {
                id,
                reason: Some(reason),
            },
        )
        .await
        .unwrap();
    RestoreContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            RestoreContractRequest {
                id,
                version: removed.data.contract.version(),
            },
        )
        .await
        .unwrap();

    let actions = kit.store.actions();
    assert_eq!(actions.len(), 4);
    for action in actions {
        let named = [kit.buyer, kit.supplier, kit.broker];
        assert_eq!(action.subject_ids, named, "{}", action.action);
    }
}

/// The edit takes one buyer off and puts another broker on the same row.
#[tokio::test]
async fn whoever_left_the_contract_is_named_in_its_later_records() {
    let kit = Kit::new();
    let owner = kit.owner();
    let contract = with_buyers(&kit, &[kit.supplier]);
    kit.brokerage(&contract, CommissionRate::PerSack(10), None);
    let id = contract.id();
    let (repositories, ports) = (&kit.repositories, &kit.ports);

    UpdateContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            UpdateContractRequest {
                additional_buyer_ids: Some(Vec::new()),
                brokerage: Some(BrokeragePatch::Set(BrokerageInput {
                    broker_id: Some(kit.carrier),
                    ..BrokerageInput::default()
                })),
                ..patch(id)
            },
        )
        .await
        .unwrap();
    CloseContractUseCase::new(repositories.clone(), ports.clone())
        .handle(&owner, CloseContractRequest { id, charge: None })
        .await
        .unwrap();

    let actions = kit.store.actions();
    assert_eq!(actions.len(), 2);
    for action in actions {
        let named = sorted(vec![kit.buyer, kit.supplier, kit.broker, kit.carrier]);
        assert_eq!(sorted(action.subject_ids), named, "{}", action.action);
    }
}

#[tokio::test]
async fn whoever_left_the_contract_and_was_forgotten_is_not_named_again() {
    let kit = Kit::new();
    let owner = kit.owner();
    let id = with_buyers(&kit, &[kit.supplier]).id();
    let (repositories, ports) = (&kit.repositories, &kit.ports);

    UpdateContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            UpdateContractRequest {
                additional_buyer_ids: Some(Vec::new()),
                ..patch(id)
            },
        )
        .await
        .unwrap();
    ForgetEncontroReasonsUseCase::new(repositories.clone())
        .handle(&kit.system(), kit.supplier, inbox("finance.PartnerPurged"))
        .await
        .unwrap();
    CloseContractUseCase::new(repositories.clone(), ports.clone())
        .handle(&owner, CloseContractRequest { id, charge: None })
        .await
        .unwrap();

    let closing = kit.store.actions().pop().unwrap();
    assert_eq!(closing.subject_ids, [kit.buyer]);
}

#[tokio::test]
async fn changing_tolerating_and_dismissing_a_notice_name_every_buyer_and_the_broker() {
    let kit = Kit::new();
    let owner = kit.owner();
    let contract = with_buyers(&kit, &[kit.supplier]);
    kit.brokerage(&contract, CommissionRate::PerSack(10), None);
    let id = contract.id();
    let (repositories, ports) = (&kit.repositories, &kit.ports);

    UpdateContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            UpdateContractRequest {
                notes: Some(Some("Retirada pela balsa".to_string())),
                ..patch(id)
            },
        )
        .await
        .unwrap();
    TolerateContractUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            TolerateContractRequest {
                id,
                tolerated: true,
            },
        )
        .await
        .unwrap();
    SetTolerancePercentUseCase::new(repositories.clone(), ports.clone())
        .handle(
            &owner,
            SetTolerancePercentRequest {
                id,
                percent: Some("1".to_string()),
            },
        )
        .await
        .unwrap();
    let mut late = kit.sale(kit.buyer, 100, "2030-01-10T15:00:00Z");
    late.allocate_to_be_fixed(id, None).unwrap();
    kit.store_sale(&late);
    ContractNoticesUseCase::new(repositories.clone(), ports.clone())
        .seen(&owner, id, "outside_period", Some(sacks(100)))
        .await
        .unwrap();

    let actions = kit.store.actions();
    assert_eq!(actions.len(), 4);
    for action in actions {
        let named = sorted(vec![kit.buyer, kit.supplier, kit.broker]);
        assert_eq!(sorted(action.subject_ids), named, "{}", action.action);
    }
}

#[tokio::test]
async fn a_buyer_of_another_company_is_not_found_and_nothing_is_saved() {
    let kit = Kit::new();
    let elsewhere = Uuid::now_v7();
    kit.partners.set(Uuid::now_v7(), elsewhere, "Outra empresa");

    let result = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), sale_request(&kit, Some(vec![elsewhere])))
        .await;

    assert_eq!(code_of(result), "partner");
    assert!(kit.store.state().contracts.is_empty());
    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn registering_refuses_buyers_on_a_purchase_a_to_be_fixed_or_a_barter_contract() {
    let kit = Kit::new();
    let usecase = RegisterContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

    let purchase = RegisterContractRequest {
        kind: "purchase".to_string(),
        partner_id: kit.producer,
        quality_items: None,
        ..sale_request(&kit, Some(vec![kit.supplier]))
    };
    assert_eq!(
        code_of(usecase.handle(&kit.owner(), purchase).await),
        "additional_buyer_ids"
    );
    let to_be_fixed = RegisterContractRequest {
        pricing: "to_be_fixed".to_string(),
        price_per_sack: None,
        payment_modality: "on_fixation".to_string(),
        payment_term_days: None,
        ..sale_request(&kit, Some(vec![kit.supplier]))
    };
    assert_eq!(
        code_of(usecase.handle(&kit.owner(), to_be_fixed).await),
        "additional_buyer_ids"
    );
    let principal = sale_request(&kit, Some(vec![kit.buyer]));
    assert_eq!(
        code_of(usecase.handle(&kit.owner(), principal).await),
        "additional_buyer_ids"
    );
    let barter = RegisterContractRequest {
        barter_purchase_ids: Some(vec![Uuid::now_v7()]),
        ..sale_request(&kit, Some(vec![kit.supplier]))
    };
    assert_eq!(
        code_of(usecase.handle(&kit.owner(), barter).await),
        "barter_several_buyers"
    );
    assert!(kit.store.state().contracts.is_empty());
}

#[tokio::test]
async fn updating_replaces_the_buyers_and_absent_leaves_them() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier]);
    let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

    let notes = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                notes: Some(Some("Grupo Horizonte".to_string())),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(
        notes.data.contract.additional_buyer_ids(),
        [kit.supplier].as_slice()
    );

    let replaced = usecase
        .handle(
            &kit.member(&["contract:update"]),
            UpdateContractRequest {
                additional_buyer_ids: Some(vec![kit.carrier, kit.producer]),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(
        replaced.data.contract.additional_buyer_ids(),
        sorted(vec![kit.carrier, kit.producer]).as_slice()
    );
    let action = kit
        .store
        .actions()
        .into_iter()
        .rfind(|action| action.action == "finance.contract.update")
        .unwrap();
    assert_eq!(
        action.before.unwrap()["additional_buyer_ids"],
        serde_json::json!([kit.supplier])
    );
    for subject in [kit.buyer, kit.supplier, kit.carrier, kit.producer] {
        assert!(action.subject_ids.contains(&subject));
    }

    let cleared = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(Vec::new()),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert!(cleared.data.contract.additional_buyer_ids().is_empty());
    assert!(
        kit.store.state().contracts[0]
            .additional_buyer_ids()
            .is_empty()
    );
}

#[tokio::test]
async fn the_same_buyers_write_nothing() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier, kit.carrier]);

    UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(vec![kit.carrier, kit.supplier]),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();

    assert!(kit.store.actions().is_empty());
}

#[tokio::test]
async fn only_an_added_buyer_is_checked_in_the_company() {
    let kit = Kit::new();
    let gone = Uuid::now_v7();
    let contract = with_buyers(&kit, &[gone]);
    let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let elsewhere = Uuid::now_v7();
    kit.partners.set(Uuid::now_v7(), elsewhere, "Outra empresa");

    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        additional_buyer_ids: Some(vec![gone, elsewhere]),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "partner"
    );
    let kept = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(vec![gone, kit.supplier]),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(
        kept.data.contract.additional_buyer_ids(),
        sorted(vec![gone, kit.supplier]).as_slice()
    );
}

#[tokio::test]
async fn updating_refuses_buyers_with_barter_or_to_be_fixed_in_either_order() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier]);
    let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        pricing: Some("to_be_fixed".to_string()),
                        price_per_sack: Some(None),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "pricing"
    );
    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        barter_purchase_ids: Some(vec![Uuid::now_v7()]),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "barter_several_buyers"
    );
    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        additional_buyer_ids: Some(vec![kit.supplier; 2]),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "additional_buyer_ids"
    );
    let ten: Vec<Uuid> = (0..10).map(|_| Uuid::now_v7()).collect();
    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        additional_buyer_ids: Some(ten),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "additional_buyer_ids"
    );
    let switched = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(Vec::new()),
                pricing: Some("to_be_fixed".to_string()),
                price_per_sack: Some(None),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(switched.data.contract.pricing(), Pricing::ToBeFixed);
    assert!(kit.store.actions().len() == 1);
}

#[tokio::test]
async fn a_buyer_with_a_sale_of_the_contract_cannot_be_removed() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier, kit.carrier]);
    let sale = kit.sale(kit.supplier, 100, "2026-03-10T15:00:00Z");
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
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
        .unwrap();
    let usecase = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone());

    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateContractRequest {
                        additional_buyer_ids: Some(vec![kit.carrier]),
                        ..patch(contract.id())
                    },
                )
                .await
        ),
        "contract_buyer_in_use"
    );
    let kept = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(vec![kit.supplier]),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(
        kept.data.contract.additional_buyer_ids(),
        [kit.supplier].as_slice()
    );
    let mut canceled = kit
        .store
        .state()
        .sales
        .iter()
        .find(|stored| stored.id() == sale.id())
        .unwrap()
        .clone();
    canceled.undo(false);
    kit.store_sale(&canceled);
    let freed = usecase
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(Vec::new()),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();
    assert!(freed.data.contract.additional_buyer_ids().is_empty());
}

#[tokio::test]
async fn buyers_change_on_a_closed_contract() {
    let kit = Kit::new();
    let mut contract = with_buyers(&kit, &[]);
    contract.close();
    kit.store.seed(|state| {
        state.contracts.clear();
        state.contracts.push(contract.clone());
    });

    let updated = UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateContractRequest {
                additional_buyer_ids: Some(vec![kit.supplier]),
                ..patch(contract.id())
            },
        )
        .await
        .unwrap();

    assert_eq!(
        updated.data.contract.additional_buyer_ids(),
        [kit.supplier].as_slice()
    );
}

#[tokio::test]
async fn a_sale_of_any_buyer_of_the_contract_is_allocated_and_owes_its_own_buyer() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier]);
    let usecase = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let of_supplier = kit.sale(kit.supplier, 100, "2026-03-10T15:00:00Z");
    let of_producer = kit.sale(kit.producer, 100, "2026-03-10T15:00:00Z");

    let allocated = usecase
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: of_supplier.id(),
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
        .unwrap();
    assert_eq!(allocated.data.contract_id(), Some(contract.id()));
    let titles = kit.store.state().titles.clone();
    let title = titles
        .iter()
        .find(|title| {
            title.origin()
                == TitleOrigin::SaleAllocation(allocated.data.whole_allocation_id().unwrap())
        })
        .unwrap();
    assert_eq!(title.partner_id(), Some(kit.supplier));

    assert_eq!(
        code_of(
            usecase
                .handle(
                    &kit.owner(),
                    UpdateSaleRequest {
                        id: of_producer.id(),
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
        ),
        "contract_mismatch"
    );
}

#[tokio::test]
async fn the_list_finds_a_contract_by_any_of_its_buyers_and_counts_them() {
    let kit = Kit::new();
    let contract = with_buyers(&kit, &[kit.supplier]);
    let usecase = ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone());
    let list = |partner_id: Uuid| ListContractsRequest {
        page: None,
        per_page: None,
        kind: None,
        partner_id: Some(partner_id),
        product_id: None,
        harvest_id: None,
        payment_modality: None,
        status: None,
        number: None,
        broker_id: None,
        signed: None,
        complete: None,
        advance_balance: None,
    };

    for partner_id in [kit.buyer, kit.supplier] {
        let found = usecase
            .handle(&kit.owner(), list(partner_id))
            .await
            .unwrap();
        assert_eq!(found.data.len(), 1);
        assert_eq!(found.data[0].contract.id(), contract.id());
    }
    let none = usecase
        .handle(&kit.owner(), list(kit.carrier))
        .await
        .unwrap();
    assert!(none.data.is_empty());
    let page = kit
        .repositories
        .contracts
        .list(
            kit.company_id,
            &ContractFilter {
                partner_id: Some(kit.supplier),
                ..ContractFilter::default()
            },
            &PageRequest::new(None, None).unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
}

#[tokio::test]
async fn the_detail_names_every_buyer_and_its_document() {
    let kit = Kit::new();
    kit.partners
        .set_document(kit.company_id, kit.buyer, "11444777000161");
    kit.partners
        .set_document(kit.company_id, kit.supplier, "11222333000181");
    let contract = with_buyers(&kit, &[kit.supplier]);

    let response = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), GetContractRequest { id: contract.id() })
        .await
        .unwrap();

    assert_eq!(response.labels.document(kit.buyer), Some("11444777000161"));
    assert_eq!(
        response.labels.document(kit.supplier),
        Some("11222333000181")
    );
    assert!(response.labels.partner(kit.supplier).is_some());
}

#[tokio::test]
async fn without_partner_read_the_detail_names_the_buyers_without_their_documents() {
    let kit = Kit::new();
    kit.partners
        .set_document(kit.company_id, kit.buyer, "11444777000161");
    kit.partners
        .set_document(kit.company_id, kit.supplier, "11222333000181");
    let contract = with_buyers(&kit, &[kit.supplier]);

    let response = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.member(&["contract:read"]),
            GetContractRequest { id: contract.id() },
        )
        .await
        .unwrap();

    assert_eq!(response.labels.document(kit.buyer), None);
    assert_eq!(response.labels.document(kit.supplier), None);
    assert!(response.labels.partner(kit.buyer).is_some());
    assert!(response.labels.partner(kit.supplier).is_some());
}

#[tokio::test]
async fn a_purchase_contract_reads_no_documents() {
    let kit = Kit::new();
    kit.partners
        .set_document(kit.company_id, kit.producer, "39053344705");
    let contract = kit.contract(
        ContractKind::Purchase,
        500,
        Pricing::Fixed(6_000),
        PaymentModality::OnDelivery,
        None,
        None,
    );

    let response = GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), GetContractRequest { id: contract.id() })
        .await
        .unwrap();

    assert_eq!(response.labels.document(kit.producer), None);
    assert!(response.labels.partner(kit.producer).is_some());
}
