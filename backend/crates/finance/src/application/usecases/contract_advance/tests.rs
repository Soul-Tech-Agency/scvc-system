use chrono::Duration;
use shared_kernel::DomainError;
use shared_kernel::idempotency::RequestKey;

use super::link::{
    LinkAdvanceRequest, LinkAdvanceUseCase, ListLinkableEntriesRequest,
    ListLinkableEntriesResponse, ListLinkableEntriesUseCase,
};
use super::register::{RegisterAdvanceRequest, RegisterAdvanceUseCase};
use super::reverse::{ReverseAdvanceRequest, ReverseAdvanceUseCase};
use super::*;
use crate::application::repositories::traits::transaction_repository::EntryAdvance;
use crate::application::usecases::brokerage::CONTRACT_STARTED;
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::transaction::get::{
    GetTransactionRequest, GetTransactionUseCase,
};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::application::usecases::transaction::update::{
    UpdateTransactionRequest, UpdateTransactionUseCase,
};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract_advance::{
    AdvanceMoveTarget, ContractAdvance, ContractAdvanceMove,
};
use crate::enterprise::entities::purchase::PurchaseDraft;
use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::transaction_origin::TransactionOrigin;

const REASON: &str = "Lançado no contrato errado.";

fn contract_of(kit: &Kit, kind: ContractKind, pricing: Pricing) -> Contract {
    kit.contract(
        kind,
        1_000,
        pricing,
        PaymentModality::OnDelivery,
        None,
        None,
    )
}

fn purchase(kit: &Kit) -> Contract {
    contract_of(kit, ContractKind::Purchase, Pricing::Fixed(12_000))
}

fn request(contract: &Contract, account: &Account, amount: i64) -> RegisterAdvanceRequest {
    RegisterAdvanceRequest {
        contract_id: contract.id(),
        account_id: account.id(),
        amount,
        paid_on: date("2026-02-05"),
        notes: None,
        above_contract_confirmed: false,
        retry: None,
    }
}

async fn save(
    kit: &Kit,
    actor: &Actor,
    request: RegisterAdvanceRequest,
) -> Result<ContractAdvanceLine, UseCaseError> {
    RegisterAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(actor, request)
        .await
        .map(|response| response.data)
}

async fn link(
    kit: &Kit,
    actor: &Actor,
    contract: &Contract,
    entry: Uuid,
) -> Result<ContractAdvanceLine, UseCaseError> {
    LinkAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(actor, link_request(contract, entry))
        .await
        .map(|response| response.data)
}

fn link_request(contract: &Contract, transaction_id: Uuid) -> LinkAdvanceRequest {
    LinkAdvanceRequest {
        contract_id: contract.id(),
        transaction_id,
        above_contract_confirmed: false,
        retry: None,
    }
}

async fn linkable(
    kit: &Kit,
    actor: &Actor,
    contract: &Contract,
    search: Option<&str>,
) -> Result<ListLinkableEntriesResponse, UseCaseError> {
    ListLinkableEntriesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .allowing_advances()
        .handle(
            actor,
            ListLinkableEntriesRequest {
                contract_id: contract.id(),
                search: search.map(str::to_string),
                page: None,
                per_page: None,
            },
        )
        .await
}

async fn offered(kit: &Kit, contract: &Contract, search: Option<&str>) -> Vec<Uuid> {
    linkable(kit, &kit.owner(), contract, search)
        .await
        .unwrap()
        .data
        .iter()
        .map(Transaction::id)
        .collect()
}

async fn undo(
    kit: &Kit,
    actor: &Actor,
    advance: &ContractAdvance,
) -> Result<ContractAdvanceLine, UseCaseError> {
    ReverseAdvanceUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            ReverseAdvanceRequest {
                id: advance.id,
                reason: REASON.to_string(),
            },
        )
        .await
}

async fn read(kit: &Kit, actor: &Actor, contract: &Contract) -> ContractView {
    GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, GetContractRequest { id: contract.id() })
        .await
        .unwrap()
        .data
}

async fn balance(kit: &Kit, contract: &Contract) -> i64 {
    let view = read(kit, &kit.owner(), contract).await;
    view.advances
        .unwrap()
        .iter()
        .map(ContractAdvanceLine::balance)
        .sum()
}

fn refusal<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(UseCaseError::Domain(DomainError::Invalid { field, .. })) => field,
        Err(UseCaseError::NotFound(_)) => "not_found",
        Err(UseCaseError::PeriodClosed { .. }) => "period_closed",
        Err(UseCaseError::Forbidden(_) | UseCaseError::ForbiddenBecause { .. }) => "forbidden",
        Err(error) => panic!("unexpected error: {error:?}"),
    }
}

/// A live part of the advance, as the next slices will write it.
fn moved(kit: &Kit, advance: &ContractAdvance, target: AdvanceMoveTarget, amount: i64) -> Uuid {
    let entry = ContractAdvanceMove {
        id: Uuid::now_v7(),
        company_id: kit.company_id,
        advance_id: advance.id,
        target,
        amount,
        moved_on: date("2026-03-01"),
        created_by: Uuid::now_v7(),
        created_at: shared_kernel::now(),
        reversed: None,
    };
    let id = entry.id;
    kit.store
        .seed(|state| state.contract_advance_moves.push(entry));
    id
}

#[tokio::test]
async fn an_advance_moves_the_account_once_and_makes_no_bill() {
    for (kind, direction) in [
        (ContractKind::Purchase, CashDirection::Out),
        (ContractKind::Sale, CashDirection::In),
    ] {
        let kit = Kit::new();
        let account = kit.account("Banco Exemplo", 0);
        let contract = contract_of(&kit, kind, Pricing::Fixed(12_000));

        let saved = save(&kit, &kit.owner(), request(&contract, &account, 2_000_000))
            .await
            .unwrap();
        save(&kit, &kit.owner(), request(&contract, &account, 1_500_000))
            .await
            .unwrap();

        assert_eq!(saved.balance(), 2_000_000);
        assert_eq!(balance(&kit, &contract).await, 3_500_000);
        let state = kit.store.state();
        assert!(state.titles.is_empty());
        assert_eq!(state.transactions.len(), 2);
        let entry = &state.transactions[0];
        assert_eq!(entry.id(), saved.advance.transaction_id);
        assert_eq!(
            (entry.direction(), entry.amount(), entry.occurred_on()),
            (direction, 2_000_000, date("2026-02-05"))
        );
    }
}

#[tokio::test]
async fn a_wrong_day_amount_account_or_contract_saves_nothing() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let card = kit.card_account("Cartão", 0);
    let contract = purchase(&kit);
    let mut closed = purchase(&kit);
    closed.close();
    kit.store.seed(|state| {
        state.contracts.retain(|stored| stored.id() != closed.id());
        state.contracts.push(closed.clone());
    });
    let other = Kit::new();
    let base = || request(&contract, &account, 1_000);

    for (request, expected) in [
        (
            RegisterAdvanceRequest {
                paid_on: today() + Duration::days(1),
                ..base()
            },
            "paid_on",
        ),
        (
            RegisterAdvanceRequest {
                paid_on: date("2025-12-31"),
                ..base()
            },
            "paid_on",
        ),
        (
            RegisterAdvanceRequest {
                amount: 0,
                ..base()
            },
            "amount",
        ),
        (
            RegisterAdvanceRequest {
                notes: Some("a".repeat(201)),
                ..base()
            },
            "notes",
        ),
        (request(&contract, &card, 1_000), "account_id"),
        (request(&closed, &account, 1_000), "contract_closed"),
        (
            request(&contract, &other.account("Outra", 0), 1_000),
            "not_found",
        ),
        (request(&purchase(&other), &account, 1_000), "not_found"),
    ] {
        assert_eq!(refusal(save(&kit, &kit.owner(), request).await), expected);
    }
    let state = kit.store.state();
    assert!(state.transactions.is_empty() && state.contract_advances.is_empty());
}

fn delivered(kit: &Kit, contract: &Contract, sacks_count: i64, open: i64) {
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(sacks_count),
        purchased_on: date("2026-02-10"),
        purchased_at: None,
        harvest_id: Some(kit.harvest.id),
    })
    .unwrap();
    purchase
        .price_by_contract(contract.id(), 12_000, None)
        .unwrap();
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.producer),
        description: "Compra de soja",
        category_id: kit.expense().id(),
        origin: TitleOrigin::Purchase(purchase.id()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-04-10"),
            amount: open,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    kit.store.seed(|state| state.purchases.push(purchase));
}

#[tokio::test]
async fn above_what_the_contract_is_still_worth_it_asks_and_never_refuses() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    delivered(&kit, &contract, 400, 2_800_000);

    let asked = save(&kit, &kit.owner(), request(&contract, &account, 11_000_000)).await;
    match asked {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "advance_above_contract");
            assert!(message.contains("R$ 10.000,00"), "{message}");
        }
        other => panic!("expected the question, got {other:?}"),
    }
    assert!(kit.store.state().transactions.is_empty());

    save(&kit, &kit.owner(), request(&contract, &account, 9_900_000))
        .await
        .unwrap();
    assert_eq!(
        refusal(save(&kit, &kit.owner(), request(&contract, &account, 100_001)).await),
        "advance_above_contract",
        "what was already advanced counts"
    );
    let confirmed = RegisterAdvanceRequest {
        above_contract_confirmed: true,
        ..request(&contract, &account, 100_001)
    };
    assert_eq!(refusal(save(&kit, &kit.owner(), confirmed).await), "ok");
}

#[tokio::test]
async fn a_contract_with_sacks_without_a_price_has_no_limit() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    for kind in [ContractKind::Purchase, ContractKind::Sale] {
        let contract = contract_of(&kit, kind, Pricing::ToBeFixed);
        assert_eq!(
            refusal(
                save(
                    &kit,
                    &kit.owner(),
                    request(&contract, &account, 900_000_000)
                )
                .await
            ),
            "ok"
        );
    }
    let fixed = contract_of(&kit, ContractKind::Sale, Pricing::ToBeFixed);
    kit.fixation(&fixed, 1_000, 14_000, "2026-02-01");
    assert_eq!(
        refusal(save(&kit, &kit.owner(), request(&fixed, &account, 14_000_001)).await),
        "advance_above_contract"
    );
}

#[tokio::test]
async fn the_same_request_twice_saves_one_advance() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let key = Uuid::now_v7();
    let actor = kit.owner();
    let send = || RegisterAdvanceRequest {
        retry: Some(RequestKey {
            key,
            request_hash: "a".repeat(64),
        }),
        ..request(&contract, &account, 2_000_000)
    };

    let first = save(&kit, &actor, send()).await.unwrap();
    let again = save(&kit, &actor, send()).await.unwrap();

    assert_eq!(again.advance.id, first.advance.id);
    assert_eq!(kit.store.state().transactions.len(), 1);
    assert_eq!(balance(&kit, &contract).await, 2_000_000);
}

#[tokio::test]
async fn reversing_takes_the_entry_out_of_the_account_and_keeps_the_history() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let saved = save(&kit, &kit.owner(), request(&contract, &account, 2_000_000))
        .await
        .unwrap();
    let used = moved(
        &kit,
        &saved.advance,
        AdvanceMoveTarget::Deduction {
            offset_id: Uuid::now_v7(),
        },
        500_000,
    );
    assert_eq!(balance(&kit, &contract).await, 1_500_000);
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &saved.advance).await),
        "contract_advance_in_use"
    );
    kit.store.seed(|state| {
        state
            .contract_advance_moves
            .retain(|entry| entry.id != used)
    });

    let reversed = undo(&kit, &kit.owner(), &saved.advance).await.unwrap();

    assert_eq!(reversed.balance(), 0);
    assert_eq!(reversed.advance.reversed.unwrap().reason, REASON);
    let action = kit.store.actions().pop().unwrap();
    assert_eq!(action.read_permission.as_deref(), Some("title:read"));
    assert!(kit.store.state().transactions[0].is_removed());
    let shown = read(&kit, &kit.owner(), &contract).await.advances.unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(balance(&kit, &contract).await, 0);
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &saved.advance).await),
        "contract_advance_reversed"
    );
}

#[tokio::test]
async fn an_advance_and_its_reversal_name_every_buyer_and_the_broker_in_the_history() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let mut contract = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    contract.set_additional_buyers(vec![kit.supplier]).unwrap();
    kit.store.seed(|state| {
        state
            .contracts
            .retain(|stored| stored.id() != contract.id());
        state.contracts.push(contract.clone());
    });
    kit.brokerage(&contract, CommissionRate::PerSack(10), None);

    let saved = save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    undo(&kit, &kit.owner(), &saved.advance).await.unwrap();

    let actions: Vec<_> = kit
        .store
        .actions()
        .into_iter()
        .filter(|action| action.action.starts_with("finance.contract_advance."))
        .collect();
    assert_eq!(actions.len(), 2);
    for action in actions {
        let named = [kit.buyer, kit.supplier, kit.broker];
        assert_eq!(action.subject_ids, named, "{}", action.action);
    }
}

#[tokio::test]
async fn a_linked_entry_stays_in_the_account_when_its_advance_is_reversed() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 2_000_000, "2026-01-10");
    let mut advance = ContractAdvance::register(&contract, &entry, None, Uuid::now_v7()).unwrap();
    advance.linked = true;
    kit.store
        .seed(|state| state.contract_advances.push(advance.clone()));
    kit.store
        .close_period(kit.company_id, account.id(), date("2026-01-01"));

    undo(&kit, &kit.owner(), &advance).await.unwrap();

    assert!(!kit.store.state().transactions[0].is_removed());
    assert_eq!(balance(&kit, &contract).await, 0);
}

#[tokio::test]
async fn a_closed_month_takes_no_advance_and_gives_none_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let saved = save(&kit, &kit.owner(), request(&contract, &account, 2_000_000))
        .await
        .unwrap();
    kit.store
        .close_period(kit.company_id, account.id(), date("2026-02-01"));

    let again = save(&kit, &kit.owner(), request(&contract, &account, 1_000)).await;

    assert_eq!(refusal(again), "period_closed");
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &saved.advance).await),
        "period_closed"
    );
    assert_eq!(balance(&kit, &contract).await, 2_000_000);
}

#[tokio::test]
async fn only_a_person_with_the_payments_permissions_registers_and_reverses() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let reads = ["contract:read", "title:read"];
    let with = |permission| kit.member(&[reads[0], reads[1], permission]);
    let (settles, deletes) = (with("settlement:create"), with("settlement:delete"));
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        [reads[0], reads[1], "settlement:create", "settlement:delete"]
            .map(str::to_string)
            .into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
    let blind = kit.member(&["settlement:create", "contract:read"]);

    for actor in [&key, &assistant, &deletes, &blind] {
        let result = save(&kit, actor, request(&contract, &account, 1_000)).await;
        assert_eq!(refusal(result), "forbidden");
    }
    let saved = save(&kit, &settles, request(&contract, &account, 1_000))
        .await
        .unwrap();
    for actor in [&key, &assistant, &settles] {
        assert_eq!(
            refusal(undo(&kit, actor, &saved.advance).await),
            "forbidden"
        );
    }
    assert_eq!(
        refusal(undo(&kit, &Kit::new().owner(), &saved.advance).await),
        "not_found"
    );
    assert_eq!(refusal(undo(&kit, &deletes, &saved.advance).await), "ok");
}

#[tokio::test]
async fn only_who_reads_contracts_and_titles_sees_the_advances() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();

    let blind = kit.member(&["contract:read"]);
    let reads = kit.member(&["contract:read", "title:read"]);
    let get = async |actor: &Actor| {
        GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(actor, GetContractRequest { id: contract.id() })
            .await
            .unwrap()
    };

    assert_eq!(get(&blind).await.data.advances, None);
    let shown = get(&reads).await;
    assert_eq!(shown.data.advances.unwrap().len(), 1);
    assert_eq!(shown.labels.account(account.id()), None);
    assert_eq!(
        get(&kit.owner()).await.labels.account(account.id()),
        Some("Banco Exemplo")
    );
}

#[tokio::test]
async fn the_entry_and_the_contract_of_a_live_advance_stay() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let saved = save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let transaction_id = saved.advance.transaction_id;
    let version = kit.store.state().transactions[0].version();
    let remove_entry = || async {
        RemoveTransactionUseCase::new(kit.repositories.clone())
            .explaining(Some("Lancei duas vezes.".to_string()))
            .handle(
                &kit.owner(),
                RemoveTransactionRequest { id: transaction_id },
            )
            .await
    };
    let recategorize = UpdateTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateTransactionRequest {
                id: transaction_id,
                version,
                direction: None,
                amount: None,
                occurred_on: None,
                description: None,
                account_id: None,
                category_id: Some(kit.expense().id()),
                planting_id: None,
                from_account_id: None,
                to_account_id: None,
            },
        )
        .await;
    let remove_contract = || async {
        RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveContractRequest {
                    id: contract.id(),
                    reason: Some("Digitado duas vezes".to_string()),
                },
            )
            .await
    };

    assert_eq!(
        refusal(remove_entry().await),
        "transaction_of_contract_advance"
    );
    assert_eq!(refusal(recategorize), "transaction_of_contract_advance");
    assert_eq!(refusal(remove_contract().await), "contract_in_use");

    undo(&kit, &kit.owner(), &saved.advance).await.unwrap();
    assert_eq!(refusal(remove_contract().await), "ok");
}

#[tokio::test]
async fn no_broker_comes_to_a_contract_with_a_live_advance() {
    use crate::application::usecases::brokerage::{
        BrokerageInput, BrokeragePatch, change_brokerage,
    };
    use crate::enterprise::value_objects::commission_rate::CommissionRate;

    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let brokered = purchase(&kit);
    kit.brokerage(&brokered, CommissionRate::PerSack(10), None);
    let contract = purchase(&kit);
    for contract in [&brokered, &contract] {
        save(&kit, &kit.owner(), request(contract, &account, 1_000))
            .await
            .unwrap();
    }
    let change = async |contract: &Contract| {
        change_brokerage(
            &kit.repositories,
            &kit.ports,
            &kit.owner(),
            contract,
            &BrokeragePatch::Set(BrokerageInput {
                broker_id: Some(kit.supplier),
                ..BrokerageInput::default()
            }),
            None,
        )
        .await
        .map(|_| ())
    };

    match change(&contract).await {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => {
            assert_eq!((field, message.as_str()), ("broker_id", CONTRACT_STARTED));
        }
        other => panic!("expected the started refusal, got {other:?}"),
    }
    assert_eq!(refusal(change(&brokered).await), "ok");
}

#[tokio::test]
async fn while_the_release_has_it_off_none_is_made_and_what_was_made_is_undone() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let saved = save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();

    let off = RegisterAdvanceUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), request(&contract, &account, 1_000))
        .await;

    assert_eq!(refusal(off), "contract_advance_unavailable");
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &saved.advance).await),
        "ok"
    );
}

#[tokio::test]
async fn linking_an_old_entry_changes_nothing_of_it_even_in_a_closed_month() {
    for (kind, direction) in [
        (ContractKind::Purchase, CashDirection::Out),
        (ContractKind::Sale, CashDirection::In),
    ] {
        let kit = Kit::new();
        let account = kit.account("Banco Exemplo", 0);
        let contract = contract_of(&kit, kind, Pricing::Fixed(12_000));
        let entry = kit.manual_transaction(&account, direction, 2_000_000, "2026-01-10");
        kit.store
            .close_period(kit.company_id, account.id(), date("2026-01-01"));

        let saved = link(&kit, &kit.owner(), &contract, entry.id())
            .await
            .unwrap();

        assert!(saved.advance.linked);
        assert_eq!(saved.paid_on, date("2026-01-10"));
        assert_eq!(balance(&kit, &contract).await, 2_000_000);
        let kept = kit.store.state().transactions.clone();
        assert_eq!(kept, [entry.clone().next_version()]);
        assert_eq!(
            refusal(link(&kit, &kit.owner(), &contract, entry.id()).await),
            "transaction_not_linkable"
        );

        undo(&kit, &kit.owner(), &saved.advance).await.unwrap();

        assert!(!kit.store.state().transactions[0].is_removed());
        let other = contract_of(&kit, kind, Pricing::Fixed(12_000));
        assert_eq!(
            refusal(link(&kit, &kit.owner(), &other, entry.id()).await),
            "ok"
        );
    }
}

#[tokio::test]
async fn only_loose_money_typed_by_hand_in_the_contracts_direction_is_linked() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let card = kit.card_account("Cartão", 0);
    let contract = purchase(&kit);
    let fits = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let received = kit.manual_transaction(&account, CashDirection::In, 1_000, "2026-01-10");
    let on_card = kit.manual_transaction(&card, CashDirection::Out, 1_000, "2026-01-10");
    let given_back = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let mut payroll = Category::new(kit.company_id, "Folha", CategoryKind::Expense).unwrap();
    payroll.mark_payroll(true).unwrap();
    let pay = Transaction::new(TransactionDraft {
        company_id: kit.company_id,
        account_id: account.id(),
        direction: CashDirection::Out,
        amount: 1_000,
        occurred_on: date("2026-01-10"),
        description: "Vale",
        origin: TransactionOrigin::Manual(payroll.id()),
    })
    .unwrap();
    let advance = save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap()
        .advance;
    moved(
        &kit,
        &advance,
        AdvanceMoveTarget::Return {
            transaction_id: given_back.id(),
        },
        1_000,
    );
    let pay_id = pay.id();
    kit.store.seed(|state| {
        state.transactions.push(pay);
        state.categories.push(payroll);
    });

    assert_eq!(offered(&kit, &contract, None).await, [fits.id()]);
    for id in [
        received.id(),
        on_card.id(),
        given_back.id(),
        pay_id,
        advance.transaction_id,
    ] {
        assert_eq!(
            refusal(link(&kit, &kit.owner(), &contract, id).await),
            "transaction_not_linkable"
        );
    }
    assert_eq!(
        refusal(link(&kit, &kit.owner(), &contract, Uuid::now_v7()).await),
        "not_found"
    );
}

#[tokio::test]
async fn the_newest_comes_first_and_the_search_takes_a_text_or_a_value() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let old = kit.manual_transaction(&account, CashDirection::Out, 2_000_000, "2026-01-10");
    let new = kit.manual_transaction(&account, CashDirection::Out, 150_050, "2026-01-20");

    assert_eq!(offered(&kit, &contract, None).await, [new.id(), old.id()]);
    assert_eq!(
        offered(&kit, &contract, Some("LANÇA")).await,
        [new.id(), old.id()]
    );
    assert_eq!(
        offered(&kit, &contract, Some("20.000,00")).await,
        [old.id()]
    );
    assert_eq!(offered(&kit, &contract, Some("1500,50")).await, [new.id()]);
    assert!(offered(&kit, &contract, Some("Sinal")).await.is_empty());
}

#[tokio::test]
async fn linking_asks_above_the_contract_and_refuses_a_closed_one() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 12_000_001, "2026-01-10");

    assert_eq!(
        refusal(link(&kit, &kit.owner(), &contract, entry.id()).await),
        "advance_above_contract"
    );
    let mut closed = purchase(&kit);
    closed.close();
    kit.store.seed(|state| {
        let stored = state
            .contracts
            .iter_mut()
            .find(|stored| stored.id() == closed.id())
            .unwrap();
        *stored = closed.clone();
    });
    assert_eq!(
        refusal(link(&kit, &kit.owner(), &closed, entry.id()).await),
        "contract_closed"
    );

    let confirmed = LinkAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(
            &kit.owner(),
            LinkAdvanceRequest {
                above_contract_confirmed: true,
                ..link_request(&contract, entry.id())
            },
        )
        .await
        .unwrap();
    assert_eq!(confirmed.data.advance.amount, 12_000_001);
}

#[tokio::test]
async fn only_a_person_who_pays_and_reads_the_entries_links_them() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let needed = [
        "contract:read",
        "title:read",
        "transaction:read",
        "settlement:create",
    ];
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        needed.map(str::to_string).into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
    let mut refused = vec![key, assistant];
    for missing in needed {
        let rest: Vec<&str> = needed.into_iter().filter(|one| *one != missing).collect();
        refused.push(kit.member(&rest));
    }

    for actor in &refused {
        assert_eq!(
            refusal(linkable(&kit, actor, &contract, None).await),
            "forbidden"
        );
        assert_eq!(
            refusal(link(&kit, actor, &contract, entry.id()).await),
            "forbidden"
        );
    }
    let stranger = Kit::new().owner();
    assert_eq!(
        refusal(linkable(&kit, &stranger, &contract, None).await),
        "not_found"
    );
    assert_eq!(
        refusal(link(&kit, &stranger, &contract, entry.id()).await),
        "not_found"
    );

    let member = kit.member(&needed);
    let shown = linkable(&kit, &member, &contract, None).await.unwrap();
    assert_eq!(shown.labels.account(account.id()), None);
    assert_eq!(
        refusal(link(&kit, &member, &contract, entry.id()).await),
        "ok"
    );
}

#[tokio::test]
async fn while_the_release_has_it_off_nothing_is_offered_nor_linked() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");

    let listed = ListLinkableEntriesUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListLinkableEntriesRequest {
                contract_id: contract.id(),
                search: None,
                page: None,
                per_page: None,
            },
        )
        .await;
    let linked = LinkAdvanceUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), link_request(&contract, entry.id()))
        .await;

    assert_eq!(refusal(listed), "contract_advance_unavailable");
    assert_eq!(refusal(linked), "contract_advance_unavailable");
}

#[tokio::test]
async fn the_entry_says_its_contract_only_to_who_sees_the_advances() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    link(&kit, &kit.owner(), &contract, entry.id())
        .await
        .unwrap();
    let shown = async |permissions: &[&str]| {
        GetTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.member(permissions),
                GetTransactionRequest { id: entry.id() },
            )
            .await
            .unwrap()
            .data
            .advance
    };

    assert_eq!(
        shown(&["transaction:read", "contract:read", "title:read"]).await,
        Some(EntryAdvance {
            contract_id: contract.id(),
            linked: true,
        })
    );
    assert_eq!(shown(&["transaction:read", "contract:read"]).await, None);
}

#[tokio::test]
async fn linking_twice_with_the_same_key_saves_one_advance() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let (key, actor) = (Uuid::now_v7(), kit.owner());
    let mut answers = Vec::new();
    for _ in 0..2 {
        answers.push(
            LinkAdvanceUseCase::new(kit.repositories.clone())
                .allowing_advances()
                .handle(
                    &actor,
                    LinkAdvanceRequest {
                        retry: Some(RequestKey {
                            key,
                            request_hash: "a".repeat(64),
                        }),
                        ..link_request(&contract, entry.id())
                    },
                )
                .await
                .unwrap(),
        );
    }

    assert_eq!(answers[0].data.advance.id, answers[1].data.advance.id);
    assert_eq!((answers[0].replayed, answers[1].replayed), (false, true));
    assert_eq!(kit.store.state().contract_advances.len(), 1);
}
