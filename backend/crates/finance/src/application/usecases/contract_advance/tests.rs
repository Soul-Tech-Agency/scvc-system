use chrono::{Duration, Utc};
use shared_kernel::events::{ActionPerformed, MovementRegistered};
use shared_kernel::idempotency::RequestKey;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{DomainError, RepositoryError};

use super::deduct::{DeductAdvanceRequest, DeductAdvanceResponse, DeductAdvanceUseCase};
use super::give_back::{GiveBackAdvanceRequest, GiveBackAdvanceResponse, GiveBackAdvanceUseCase};
use super::link::{
    LinkAdvanceRequest, LinkAdvanceUseCase, ListLinkableEntriesRequest,
    ListLinkableEntriesResponse, ListLinkableEntriesUseCase,
};
use super::register::{RegisterAdvanceRequest, RegisterAdvanceUseCase};
use super::reverse::{ReverseAdvanceRequest, ReverseAdvanceUseCase};
use super::undo_return::{UndoReturnRequest, UndoReturnUseCase};
use super::*;
use crate::application::repositories::traits::transaction_repository::EntryAdvance;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::CONTRACT_STARTED;
use crate::application::usecases::contract::close::{CloseContractRequest, CloseContractUseCase};
use crate::application::usecases::contract::figures::ContractView;
use crate::application::usecases::contract::get::{GetContractRequest, GetContractUseCase};
use crate::application::usecases::contract::list::{ListContractsRequest, ListContractsUseCase};
use crate::application::usecases::contract::remove::{
    RemoveContractRequest, RemoveContractUseCase,
};
use crate::application::usecases::contract::reopen::{
    ReopenContractRequest, ReopenContractUseCase,
};
use crate::application::usecases::fixation::get::{GetFixationRequest, GetFixationUseCase};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::not_charged::origin_guard::DEDUCTION_LIVE;
use crate::application::usecases::not_charged::reverse::{
    ReverseOffsetRequest, ReverseOffsetUseCase,
};
use crate::application::usecases::purchase::ContractInput;
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::purchase::reject::{
    RejectPurchaseRequest, RejectPurchaseUseCase,
};
use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::usecases::title::get::{
    GetTitleRequest, GetTitleResponse, GetTitleUseCase,
};
use crate::application::usecases::transaction::get::{
    GetTransactionRequest, GetTransactionUseCase,
};
use crate::application::usecases::transaction::remove::{
    RemoveTransactionRequest, RemoveTransactionUseCase,
};
use crate::application::usecases::transaction::update::{
    UpdateTransactionRequest, UpdateTransactionUseCase,
};
use crate::application::usecases::undo_check::{UndoAccounts, UndoTargets, check_undo};
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::category::Category;
use crate::enterprise::entities::contract_advance::{
    AdvanceMoveTarget, ContractAdvance, ContractAdvanceMove,
};
use crate::enterprise::entities::offset::Offset;
use crate::enterprise::entities::purchase::PurchaseDraft;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};
use crate::enterprise::entities::transaction::{Transaction, TransactionDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::cash_direction::CashDirection;
use crate::enterprise::value_objects::category_kind::CategoryKind;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::producer_note::ProducerNote;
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

fn bill(kit: &Kit, id: Uuid) -> Title {
    let state = kit.store.state();
    let stored = state.titles.iter().find(|title| title.id() == id);
    stored.unwrap().clone()
}

async fn deduct(
    kit: &Kit,
    actor: &Actor,
    title: &Title,
    amount: i64,
) -> Result<DeductAdvanceResponse, UseCaseError> {
    DeductAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(
            actor,
            DeductAdvanceRequest {
                title_id: title.id(),
                version: bill(kit, title.id()).version(),
                amount,
                retry: None,
            },
        )
        .await
}

async fn give_back(kit: &Kit, actor: &Actor, offset_id: Uuid) -> Result<(), UseCaseError> {
    let title_id = kit
        .store
        .state()
        .settlements
        .iter()
        .find(|settlement| settlement.offset_id() == Some(offset_id))
        .map(|settlement| settlement.title_id())
        .unwrap();
    ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ReverseOffsetRequest {
                id: offset_id,
                reason: REASON.to_string(),
                version: bill(kit, title_id).version(),
            },
        )
        .await
        .map(|_| ())
}

fn offsets(kit: &Kit) -> Vec<(Uuid, i64)> {
    let state = kit.store.state();
    let live = state
        .offsets
        .iter()
        .filter(|offset| offset.deleted_at().is_none());
    live.map(|offset| (offset.id(), offset.amount())).collect()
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
                notes: Some("a".repeat(10_001)),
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

fn delivered(kit: &Kit, contract: &Contract, sacks_count: i64, open: i64) -> Title {
    delivered_due(kit, contract, sacks_count, open, "2026-04-10")
}

fn delivered_due(kit: &Kit, contract: &Contract, sacks_count: i64, open: i64, due: &str) -> Title {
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
            due_on: date(due),
            amount: open,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    kit.store.seed(|state| state.purchases.push(purchase));
    title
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
async fn what_was_typed_in_an_advance_is_for_a_person_on_the_screen() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let saved = save(
        &kit,
        &kit.owner(),
        RegisterAdvanceRequest {
            notes: Some("Sinal combinado com João".to_string()),
            ..request(&contract, &account, 1_000)
        },
    )
    .await
    .unwrap();
    let action = kit.store.actions().pop().unwrap();
    assert_eq!(action.read_permission.as_deref(), Some("title:read"));
    undo(&kit, &kit.owner(), &saved.advance).await.unwrap();
    let reads = ["contract:read", "title:read"];
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        reads.map(str::to_string).into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

    for (actor, notes, reason) in [
        (kit.member(&reads), Some("Sinal combinado com João"), REASON),
        (key, None, ""),
        (assistant, None, ""),
    ] {
        let shown = read(&kit, &actor, &contract).await.advances.unwrap();
        let advance = &shown[0].advance;
        assert_eq!(advance.notes.as_deref(), notes);
        assert_eq!(advance.reversed.as_ref().unwrap().reason, reason);
    }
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

#[tokio::test]
async fn a_deduction_takes_the_oldest_money_first_and_moves_no_account() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let newer = RegisterAdvanceRequest {
        paid_on: date("2026-02-06"),
        ..request(&contract, &account, 1_500_000)
    };
    save(&kit, &kit.owner(), newer).await.unwrap();
    save(&kit, &kit.owner(), request(&contract, &account, 2_000_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 400, 3_200_000);

    let saved = deduct(&kit, &kit.owner(), &title, 3_000_000).await.unwrap();

    assert_eq!(
        (saved.open_amount, saved.balance, saved.replayed),
        (200_000, 500_000, false)
    );
    assert_eq!(bill(&kit, title.id()).open_amount(), 200_000);
    assert_eq!(balance(&kit, &contract).await, 500_000);
    let amounts: Vec<i64> = offsets(&kit).iter().map(|offset| offset.1).collect();
    assert_eq!(amounts, [2_000_000, 1_000_000]);
    assert_eq!(kit.store.state().transactions.len(), 2);
}

#[tokio::test]
async fn an_advance_received_is_deducted_from_the_part_of_its_own_contract_only() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let mine = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    let other = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    save(&kit, &kit.owner(), request(&mine, &account, 100_000))
        .await
        .unwrap();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let split = SetSaleAllocationsUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &kit.owner(),
        SetSaleAllocationsRequest {
            id: sale.id(),
            version: sale.version(),
            allocations: [&mine, &other]
                .map(|contract| LineRequest {
                    contract_id: contract.id(),
                    quantity: sacks(40),
                })
                .into(),
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: false,
            correction: None,
        },
    )
    .await
    .unwrap()
    .data;
    let bill_of = |contract: &Contract| {
        let origin = TitleOrigin::SaleAllocation(split.allocation_of(contract.id()).unwrap().id());
        let state = kit.store.state();
        let found = state.titles.iter().find(|title| title.origin() == origin);
        found.unwrap().clone()
    };
    let (its, others) = (bill_of(&mine), bill_of(&other));

    assert_eq!(
        refusal(deduct(&kit, &kit.owner(), &others, 1_000).await),
        "amount"
    );
    let saved = deduct(&kit, &kit.owner(), &its, 100_000).await.unwrap();

    assert_eq!(saved.balance, 0);
    assert_eq!(
        bill(&kit, its.id()).open_amount(),
        its.open_amount() - 100_000
    );
}

#[tokio::test]
async fn a_closed_contract_and_a_load_of_a_closed_month_still_take_the_deduction() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 5_000);
    kit.store.seed(|state| {
        for stored in &mut state.contracts {
            stored.close();
        }
    });
    kit.store.close_month(kit.company_id, date("2026-02-01"));

    let saved = deduct(&kit, &kit.owner(), &title, 1_000).await.unwrap();

    assert_eq!(saved.open_amount, 4_000);
    let offset = kit.store.state().offsets[0].clone();
    assert_eq!(offset.settled_on(), today());
}

#[tokio::test]
async fn a_bill_that_can_not_take_the_deduction_refuses_it_and_nothing_is_saved() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 1_500);
    let marked = delivered(&kit, &contract, 100, 5_000);
    let loose = kit.manual_title(TitleKind::Payable, "2026-04-10", 5_000);
    let undone = delivered(&kit, &contract, 100, 5_000);
    kit.store.seed(|state| {
        let find = |title: &&mut Title| title.id() == marked.id();
        let stored = state.titles.iter_mut().find(find).unwrap();
        stored
            .reimburse(1, kit.supplier, date("2026-03-10"))
            .unwrap();
        let TitleOrigin::Purchase(id) = undone.origin() else {
            panic!("not a purchase's bill");
        };
        let load = state.purchases.iter_mut().find(|load| load.id() == id);
        load.unwrap().undo(true, None);
    });
    let commits = kit.store.commits();

    for (title, amount, expected) in [
        (&title, 0, "amount"),
        (&title, 1_501, "amount"),
        (&undone, 2_001, "contract_advance_bill_undone"),
        (&marked, 2_001, "title_has_settlements"),
        (&marked, 1_000, "title_has_settlements"),
        (&loose, 1_000, "contract_advance_other_bill"),
    ] {
        assert_eq!(
            refusal(deduct(&kit, &kit.owner(), title, amount).await),
            expected
        );
    }
    assert_eq!(
        refusal(deduct(&kit, &Kit::new().owner(), &title, 1_000).await),
        "not_found"
    );
    let stale = DeductAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(
            &kit.owner(),
            DeductAdvanceRequest {
                title_id: title.id(),
                version: title.version() + 1,
                amount: 1_000,
                retry: None,
            },
        )
        .await;
    assert!(matches!(
        stale,
        Err(UseCaseError::Repository(RepositoryError::Conflict(_)))
    ));
    assert_eq!(kit.store.commits(), commits);
    assert!(kit.store.state().offsets.is_empty());
}

#[tokio::test]
async fn a_deduction_undone_opens_the_bill_and_gives_the_balance_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let advance = save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap()
        .advance;
    let title = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &title, 2_000).await.unwrap();
    let offset_id = offsets(&kit)[0].0;
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &advance).await),
        "contract_advance_in_use"
    );

    give_back(&kit, &kit.owner(), offset_id).await.unwrap();

    assert_eq!(bill(&kit, title.id()).open_amount(), 5_000);
    assert_eq!(balance(&kit, &contract).await, 2_000);
    let kept = kit.store.state().contract_advance_moves[0].clone();
    assert_eq!(kept.reversed.unwrap().reason, REASON);
    assert!(offsets(&kit).is_empty());
    assert_eq!(
        refusal(give_back(&kit, &kit.owner(), offset_id).await),
        "not_found"
    );
    assert_eq!(refusal(undo(&kit, &kit.owner(), &advance).await), "ok");
}

#[tokio::test]
async fn a_deduction_stays_while_its_bill_is_owed_to_who_paid_the_rest_or_its_month_is_closed() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let marked = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &marked, 1_000).await.unwrap();
    kit.store.seed(|state| {
        let find = |title: &&mut Title| title.id() == marked.id();
        let stored = state.titles.iter_mut().find(find).unwrap();
        stored.reimburse(1, kit.supplier, today()).unwrap();
    });
    let closed = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &closed, 1_000).await.unwrap();
    let [first, second] = offsets(&kit)[..] else {
        panic!("two deductions");
    };

    assert_eq!(
        refusal(give_back(&kit, &kit.owner(), first.0).await),
        "installment_marked_for_reimbursement"
    );
    kit.store.close_month(kit.company_id, today());
    assert_eq!(
        refusal(give_back(&kit, &kit.owner(), second.0).await),
        "period_closed"
    );
    assert_eq!(balance(&kit, &contract).await, 0);
}

#[tokio::test]
async fn deducting_asks_who_pays_and_undoing_who_reverses_payments_always_on_screen() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 5_000);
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

    for actor in [&key, &assistant, &deletes] {
        assert_eq!(
            refusal(deduct(&kit, actor, &title, 1_000).await),
            "forbidden"
        );
    }
    deduct(&kit, &settles, &title, 1_000).await.unwrap();
    let offset_id = offsets(&kit)[0].0;
    for actor in [&key, &assistant, &settles] {
        assert_eq!(
            refusal(give_back(&kit, actor, offset_id).await),
            "forbidden"
        );
    }
    assert_eq!(refusal(give_back(&kit, &deletes, offset_id).await), "ok");
}

#[tokio::test]
async fn deducting_twice_with_the_same_key_deducts_once_and_with_the_switch_off_never() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 5_000);
    let (key, actor) = (Uuid::now_v7(), kit.owner());
    let send = || DeductAdvanceRequest {
        title_id: title.id(),
        version: title.version(),
        amount: 1_000,
        retry: Some(RequestKey {
            key,
            request_hash: "a".repeat(64),
        }),
    };

    let off = DeductAdvanceUseCase::new(kit.repositories.clone())
        .handle(&actor, send())
        .await;
    assert_eq!(refusal(off), "contract_advance_unavailable");
    for replayed in [false, true] {
        let answer = DeductAdvanceUseCase::new(kit.repositories.clone())
            .allowing_advances()
            .handle(&actor, send())
            .await
            .unwrap();
        assert_eq!(
            (answer.open_amount, answer.balance, answer.replayed),
            (4_000, 1_000, replayed)
        );
    }
    assert_eq!(offsets(&kit).len(), 1);
}

fn load_of(title: &Title) -> Uuid {
    let TitleOrigin::Purchase(id) = title.origin() else {
        panic!("not a purchase's bill");
    };
    id
}

async fn may_undo(kit: &Kit, title: &Title) -> Result<UndoAccounts, UseCaseError> {
    let targets = UndoTargets {
        purchase_ids: vec![load_of(title)],
        ..UndoTargets::default()
    };
    check_undo(
        &kit.repositories,
        &*kit.fiscal_notes,
        &kit.owner(),
        &targets,
    )
    .await
}

/// The stock's event of a purchase, or of the movement it reverses, undone.
async fn undone(kit: &Kit, purchase_id: Option<Uuid>, reverses_id: Uuid) {
    let movement = MovementRegistered {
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
        kind: MovementKind::Reversal,
        transfer_purpose: None,
        counterparty_id: None,
        source_ticket_id: None,
        input_purchase_id: None,
        purchase_id,
        reverses_id: Some(reverses_id),
        occurred_at: Utc::now(),
        changes: Vec::new(),
    };
    ApplyMovementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.system(),
            ApplyMovementRequest {
                movement,
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .unwrap();
}

fn status(kit: &Kit, title: &Title) -> CommercialStatus {
    let state = kit.store.state();
    let load = state
        .purchases
        .iter()
        .find(|load| load.id() == load_of(title));
    load.unwrap().status()
}

/// As one made on another day.
fn deducted_on(kit: &Kit, advance: &ContractAdvance, title: &Title, amount: i64, on: &str) {
    let mut title = bill(kit, title.id());
    let planned = Offset::deduct_advance(&mut title, amount, date(on), Uuid::now_v7()).unwrap();
    let target = AdvanceMoveTarget::Deduction {
        offset_id: planned.offset.id(),
    };
    moved(kit, advance, target, amount);
    kit.store_title(&title);
    kit.store.seed(|state| {
        state.offsets.push(planned.offset);
        state.settlements.extend(planned.settlements);
    });
}

/// The code and the text a person reads.
fn told<T>(result: Result<T, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Detailed(refused)) => (refused.code, refused.message),
        Err(UseCaseError::Domain(
            DomainError::Rule { code, message }
            | DomainError::Invalid {
                field: code,
                message,
            },
        )) => (code, message),
        Err(error) => panic!("unexpected error: {error:?}"),
        Ok(_) => panic!("not refused"),
    }
}

async fn allocate(
    kit: &Kit,
    sale: &Sale,
    contract: &Contract,
    quantity: i64,
) -> Result<Sale, UseCaseError> {
    let stored = || {
        let state = kit.store.state();
        let found = state.sales.iter().find(|stored| stored.id() == sale.id());
        found.unwrap().clone()
    };
    let version = stored().version();
    SetSaleAllocationsUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &kit.owner(),
        SetSaleAllocationsRequest {
            id: sale.id(),
            version,
            allocations: vec![LineRequest {
                contract_id: contract.id(),
                quantity,
            }],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: true,
            correction: None,
        },
    )
    .await
    .map(|_| stored())
}

/// The bill of the sale's only part.
fn bill_of(kit: &Kit, sale: &Sale) -> Title {
    let origin = TitleOrigin::SaleAllocation(sale.allocations().active()[0].id());
    let state = kit.store.state();
    let found = state.titles.iter().find(|title| title.origin() == origin);
    found.unwrap().clone()
}

/// A sale of 100 sacas on a contract with an advance of 1.000,00, not deducted yet.
async fn sold(kit: &Kit) -> (Contract, ContractAdvance, Sale, Title) {
    sold_on(
        kit,
        contract_of(kit, ContractKind::Sale, Pricing::Fixed(12_000)),
    )
    .await
}

/// The same with 60 of the sacas still without a price: the only kind of sale with a bill that may
/// be canceled.
async fn sold_in_part(kit: &Kit) -> (Contract, ContractAdvance, Sale, Title) {
    let contract = contract_of(kit, ContractKind::Sale, Pricing::Fixed(12_000));
    let (contract, advance, sale, _) = sold_on(kit, contract).await;
    let sale = allocate(kit, &sale, &contract, sacks(40)).await.unwrap();
    let title = bill_of(kit, &sale);
    (contract, advance, sale, title)
}

async fn sold_on(kit: &Kit, contract: Contract) -> (Contract, ContractAdvance, Sale, Title) {
    let account = kit.account("Banco Exemplo", 0);
    let line = save(kit, &kit.owner(), request(&contract, &account, 100_000))
        .await
        .unwrap();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let sale = allocate(kit, &sale, &contract, sacks(100)).await.unwrap();
    let title = bill_of(kit, &sale);
    (contract, line.advance, sale, title)
}

async fn cancel(kit: &Kit, sale: &Sale) -> Result<(), UseCaseError> {
    CancelSaleUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .map(|_| ())
}

#[tokio::test]
async fn an_undone_purchase_gives_what_was_deducted_back_to_its_contract() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    for amount in [1_500, 500] {
        save(&kit, &kit.owner(), request(&contract, &account, amount))
            .await
            .unwrap();
    }
    let title = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &title, 2_000).await.unwrap();

    let held = may_undo(&kit, &title).await.unwrap();

    assert_eq!(
        held.titles.get(&title.id()),
        Some(&bill(&kit, title.id()).version())
    );
    assert_eq!(balance(&kit, &contract).await, 0);

    undone(&kit, Some(load_of(&title)), Uuid::now_v7()).await;
    undone(&kit, Some(load_of(&title)), Uuid::now_v7()).await;

    assert!(bill(&kit, title.id()).is_reversed());
    assert_eq!(status(&kit, &title), CommercialStatus::Canceled);
    assert_eq!(balance(&kit, &contract).await, 2_000);
    let state = kit.store.state();
    assert_eq!(state.contract_advance_moves.len(), 2);
    for entry in &state.contract_advance_moves {
        assert!(!entry.is_live());
    }
    assert_eq!(state.transactions.len(), 2);
}

#[tokio::test]
async fn with_money_paid_too_the_purchase_is_not_undone_and_nothing_goes_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &title, 2_000).await.unwrap();
    kit.pay(&bill(&kit, title.id()), 3_000);

    let (code, _) = told(may_undo(&kit, &title).await);

    assert_eq!(code, "title_has_settlements");

    undone(&kit, Some(load_of(&title)), Uuid::now_v7()).await;

    assert_eq!(status(&kit, &title), CommercialStatus::Reverted);
    assert_eq!(bill(&kit, title.id()).settled(), 5_000);
    assert_eq!(balance(&kit, &contract).await, 0);
}

#[tokio::test]
async fn a_load_deducted_in_a_closed_month_is_not_undone_but_the_stocks_event_takes_it_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let advance = save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap()
        .advance;
    let title = delivered(&kit, &contract, 100, 5_000);
    deducted_on(&kit, &advance, &title, 2_000, "2026-03-05");
    kit.store.close_month(kit.company_id, date("2026-03-01"));

    assert_eq!(refusal(may_undo(&kit, &title).await), "period_closed");

    undone(&kit, Some(load_of(&title)), Uuid::now_v7()).await;

    assert!(bill(&kit, title.id()).is_reversed());
    assert_eq!(balance(&kit, &contract).await, 2_000);
}

#[tokio::test]
async fn a_purchase_the_stock_rejects_gives_the_deduction_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 2_000))
        .await
        .unwrap();
    let title = delivered(&kit, &contract, 100, 5_000);
    deduct(&kit, &kit.owner(), &title, 2_000).await.unwrap();

    RejectPurchaseUseCase::new(kit.repositories.clone())
        .handle(
            &kit.system(),
            RejectPurchaseRequest {
                purchase_id: load_of(&title),
                code: "insufficient_stock".to_string(),
                inbox: inbox("finance.PurchaseRejected"),
            },
        )
        .await
        .unwrap();

    assert!(bill(&kit, title.id()).is_reversed());
    assert_eq!(status(&kit, &title), CommercialStatus::Canceled);
    assert_eq!(balance(&kit, &contract).await, 2_000);
}

#[tokio::test]
async fn an_undone_or_canceled_sale_gives_what_was_deducted_back_to_its_contract() {
    for canceled in [false, true] {
        let kit = Kit::new();
        let (contract, _, sale, title) = match canceled {
            true => sold_in_part(&kit).await,
            false => sold(&kit).await,
        };
        deduct(&kit, &kit.owner(), &title, 100_000).await.unwrap();
        let targets = UndoTargets {
            movement_ids: vec![sale.movement_id()],
            ..UndoTargets::default()
        };
        check_undo(
            &kit.repositories,
            &*kit.fiscal_notes,
            &kit.owner(),
            &targets,
        )
        .await
        .unwrap();

        if canceled {
            cancel(&kit, &sale).await.unwrap();
        } else {
            undone(&kit, None, sale.movement_id()).await;
        }

        assert!(bill(&kit, title.id()).is_reversed());
        assert_eq!(balance(&kit, &contract).await, 100_000);
    }
}

#[tokio::test]
async fn a_sale_deducted_in_a_closed_month_is_not_canceled() {
    let kit = Kit::new();
    let (contract, advance, sale, title) = sold_in_part(&kit).await;
    deducted_on(&kit, &advance, &title, 100_000, "2026-04-05");
    kit.store.close_month(kit.company_id, date("2026-04-01"));

    assert_eq!(refusal(cancel(&kit, &sale).await), "period_closed");

    assert_eq!(bill(&kit, title.id()).settled(), 100_000);
    assert_eq!(balance(&kit, &contract).await, 0);
}

#[tokio::test]
async fn a_deducted_load_changes_contract_only_after_the_deduction_is_undone() {
    let kit = Kit::new();
    let (_, _, sale, title) = sold(&kit).await;
    let other = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    deduct(&kit, &kit.owner(), &title, 100_000).await.unwrap();

    assert_eq!(
        told(allocate(&kit, &sale, &other, sacks(100)).await),
        ("title_has_settlements", DEDUCTION_LIVE.to_string())
    );

    give_back(&kit, &kit.owner(), offsets(&kit)[0].0)
        .await
        .unwrap();
    let read_before = bill(&kit, title.id());
    let changed = allocate(&kit, &sale, &other, sacks(100)).await.unwrap();

    assert_eq!(bill_of(&kit, &changed).settled(), 0);
    let mut late = Changes::audited(ActionPerformed::new(
        &kit.owner(),
        "finance.test",
        "title",
        title.id(),
    ));
    late.titles.push(Stored::Changed(read_before));
    assert!(matches!(
        kit.repositories.unit_of_work.commit(late).await,
        Err(RepositoryError::Conflict(_))
    ));
}

#[tokio::test]
async fn a_price_does_not_end_the_part_of_a_sale_that_has_a_deduction() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    save(&kit, &kit.owner(), request(&contract, &account, 100_000))
        .await
        .unwrap();
    let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
    let split = allocate(&kit, &sale, &contract, sacks(40)).await.unwrap();
    let title = bill_of(&kit, &split);
    deduct(&kit, &kit.owner(), &title, 100_000).await.unwrap();

    let result = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: split.id(),
                buyer_id: None,
                price_per_sack: Some(6_500),
                contract_id: None,
                due_on: None,
                version: Some(split.version()),
                confirm_end_allocations: Some(true),
                confirm_over_contract: None,
            },
        )
        .await;

    assert_eq!(
        told(result),
        ("sale_split_locked", DEDUCTION_LIVE.to_string())
    );
    assert_eq!(bill(&kit, title.id()).settled(), 100_000);
}

async fn opened(kit: &Kit, actor: &Actor, title: &Title) -> GetTitleResponse {
    GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .allowing_advances()
        .handle(actor, GetTitleRequest { id: title.id() })
        .await
        .unwrap()
}

async fn page(kit: &Kit, actor: &Actor, contract: &Contract) -> ContractView {
    GetContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .allowing_advances()
        .handle(actor, GetContractRequest { id: contract.id() })
        .await
        .unwrap()
        .data
}

#[tokio::test]
async fn the_bill_says_what_can_be_deducted_to_who_reads_contracts() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    for amount in [1_500, 500] {
        save(&kit, &kit.owner(), request(&contract, &account, amount))
            .await
            .unwrap();
    }
    let title = delivered(&kit, &contract, 100, 1_800);
    let reader = kit.member(&["title:read", "contract:read"]);

    let shown = opened(&kit, &reader, &title)
        .await
        .contract_advance
        .unwrap();

    assert_eq!(shown.contract.id(), contract.id());
    assert_eq!(shown.available, 1_800);
    assert_eq!(shown.tax_withheld, 0);
    let left: Vec<i64> = shown.lines.iter().map(|line| line.balance()).collect();
    assert_eq!(left, [1_500, 500]);
    let blind = kit.member(&["title:read"]);
    assert_eq!(opened(&kit, &blind, &title).await.contract_advance, None);
    let off = GetTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&reader, GetTitleRequest { id: title.id() })
        .await
        .unwrap();
    assert_eq!(off.contract_advance, None);

    deduct(&kit, &kit.owner(), &title, 1_800).await.unwrap();

    let closed = opened(&kit, &reader, &title).await;
    assert_eq!(closed.contract_advance, None);
    assert_eq!(closed.labels.advance_share(title.id()), 1_800);
    let hidden = opened(&kit, &blind, &title).await;
    assert_eq!(hidden.labels.advance_share(title.id()), 0);
    assert_eq!(hidden.data.title.settled(), 1_800);
    let mut ids = LabelIds::default();
    ask_advances(&blind, &mut ids);
    assert!(ids.title_money && !ids.advance_shares);
    ask_advances(&reader, &mut ids);
    assert!(ids.advance_shares);
    assert_eq!(closed.labels.not_charged_share(title.id(), None), 0);
}

#[tokio::test]
async fn the_contract_lists_the_bills_to_deduct_from_the_first_due_first() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let later = delivered_due(&kit, &contract, 100, 5_000, "2026-05-10");
    let sooner = delivered(&kit, &contract, 100, 1_000);
    let paid = delivered(&kit, &contract, 100, 700);
    kit.pay(&paid, 700);
    delivered(&kit, &purchase(&kit), 100, 900);
    let bills = async || page(&kit, &kit.owner(), &contract).await.open_bills;
    assert_eq!(bills().await, Some(Vec::new()));
    save(&kit, &kit.owner(), request(&contract, &account, 1_200))
        .await
        .unwrap();

    let expected = |title: &Title, due: &str, open_amount: i64| BillToDeduct {
        title_id: title.id(),
        load_on: date("2026-02-10"),
        fixation: false,
        due_on: date(due),
        open_amount,
    };
    assert_eq!(
        bills().await,
        Some(vec![
            expected(&sooner, "2026-04-10", 1_000),
            expected(&later, "2026-05-10", 5_000),
        ])
    );
    let blind = kit.member(&["contract:read"]);
    assert_eq!(page(&kit, &blind, &contract).await.open_bills, None);
    assert_eq!(read(&kit, &kit.owner(), &contract).await.open_bills, None);

    deduct(&kit, &kit.owner(), &sooner, 1_000).await.unwrap();

    let after = page(&kit, &kit.owner(), &contract).await;
    assert_eq!(
        after.open_bills,
        Some(vec![expected(&later, "2026-05-10", 5_000)])
    );
    let advances = after.advances.unwrap();
    let made = &advances[0].moves[0];
    assert_eq!(made.title_id, Some(sooner.id()));
    assert_eq!(made.load_on, Some(date("2026-02-10")));
}

#[tokio::test]
async fn the_part_of_a_sale_is_listed_with_the_day_of_the_sale() {
    let kit = Kit::new();
    let (contract, _, sale, title) = sold(&kit).await;

    let bills = page(&kit, &kit.owner(), &contract)
        .await
        .open_bills
        .unwrap();

    assert_eq!(bills.len(), 1);
    assert_eq!(bills[0].title_id, title.id());
    assert_eq!(bills[0].load_on, sale.sold_on());
}

#[tokio::test]
async fn a_deduction_comes_off_the_net_and_never_changes_the_withheld_tax() {
    let kit = Kit::new();
    kit.withholding_tax("Funrural", 150, true);
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        sacks(100),
    );
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 500_000))
        .await
        .unwrap();
    let load = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterPurchaseRequest {
                farm: false,
                retry: None,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                harvest_id: Some(kit.harvest.id),
                quantity: sacks(100),
                purchased_on: date("2026-02-10"),
                purchased_at: None,
                spot_price: None,
                contract: Some(ContractInput {
                    contract_id: contract.id(),
                    board_price_id: None,
                }),
                producer_note: Some(ProducerNote::WithNote),
                withholding_tax_ids: None,
                withholding_reason: None,
                installments: None,
            },
        )
        .await
        .unwrap()
        .data;
    let titles = kit.store.live_titles();
    let its = TitleOrigin::Purchase(load.id());
    let title = titles.iter().find(|title| title.origin() == its).unwrap();
    let guides = || {
        let mut titles = kit.store.live_titles();
        titles.retain(|title| matches!(title.origin(), TitleOrigin::MonthlyWithholding(_)));
        titles
    };
    let guide = guides();
    assert_eq!(guide.len(), 1);
    assert_eq!(guide[0].amount(), 18_000);
    let offered = opened(&kit, &kit.owner(), title).await.contract_advance;
    assert_eq!(offered.unwrap().tax_withheld, 18_000);

    let saved = deduct(&kit, &kit.owner(), title, 500_000).await.unwrap();

    assert_eq!(saved.open_amount, 682_000);
    assert_eq!(guides(), guide);
    let state = kit.store.state();
    let stored = state
        .purchases
        .iter()
        .find(|stored| stored.id() == load.id());
    assert_eq!(stored.unwrap().withheld_value(), Some(18_000));
}

#[tokio::test]
async fn deducting_and_undoing_never_change_the_brokers_commission_nor_his_bill() {
    let kit = Kit::new();
    let contract = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    let brokerage = kit.brokerage(
        &contract,
        CommissionRate::Percentage(50),
        Some("2026-06-30"),
    );
    let (_, _, _, title) = sold_on(&kit, contract).await;
    let earned = (kit.commissions(), kit.broker_payable(brokerage.id()));
    assert_eq!(earned.0[0].value(), Some(6_000));
    assert_eq!(earned.1.as_ref().unwrap().amount(), 6_000);

    deduct(&kit, &kit.owner(), &title, 100_000).await.unwrap();
    assert_eq!(
        (kit.commissions(), kit.broker_payable(brokerage.id())),
        earned
    );

    let (offset_id, _) = offsets(&kit)[0];
    give_back(&kit, &kit.owner(), offset_id).await.unwrap();
    assert_eq!(
        (kit.commissions(), kit.broker_payable(brokerage.id())),
        earned
    );
}

#[tokio::test]
async fn the_warning_on_paying_a_broker_counts_only_what_was_deducted_as_received() {
    let kit = Kit::new();
    let contract = contract_of(&kit, ContractKind::Sale, Pricing::Fixed(12_000));
    let brokerage = kit.brokerage(
        &contract,
        CommissionRate::Percentage(50),
        Some("2026-06-30"),
    );
    let (_, _, _, title) = sold_on(&kit, contract).await;
    let payable = kit.broker_payable(brokerage.id()).unwrap();
    let owed = async || {
        opened(&kit, &kit.owner(), &payable)
            .await
            .contract_sales_open_amount
    };

    assert_eq!(owed().await, Some(1_200_000));
    deduct(&kit, &kit.owner(), &title, 40_000).await.unwrap();
    assert_eq!(owed().await, Some(1_160_000));
}

#[tokio::test]
async fn removing_a_contract_says_how_each_kind_of_advance_leaves_it() {
    for (registered, linked, expected) in [
        (
            true,
            false,
            "O contrato tem adiantamento e não pode ser removido. Estorne o adiantamento antes.",
        ),
        (
            false,
            true,
            "O contrato tem um lançamento ligado como adiantamento e não pode ser removido. Desligue o lançamento do contrato antes.",
        ),
        (
            true,
            true,
            "O contrato tem adiantamentos e não pode ser removido. Estorne os adiantamentos registrados e desligue do contrato os lançamentos ligados antes.",
        ),
    ] {
        let kit = Kit::new();
        let account = kit.account("Banco Exemplo", 0);
        let contract = purchase(&kit);
        if registered {
            save(&kit, &kit.owner(), request(&contract, &account, 1_000))
                .await
                .unwrap();
        }
        if linked {
            let entry = kit.manual_transaction(&account, CashDirection::Out, 2_000, "2026-01-10");
            link(&kit, &kit.owner(), &contract, entry.id())
                .await
                .unwrap();
        }

        let removed = RemoveContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RemoveContractRequest {
                    id: contract.id(),
                    reason: Some("Digitado duas vezes".to_string()),
                },
            )
            .await;

        assert_eq!(told(removed), ("contract_in_use", expected.to_string()));
    }
}

fn return_request(contract: &Contract, account: &Account, amount: i64) -> GiveBackAdvanceRequest {
    GiveBackAdvanceRequest {
        contract_id: contract.id(),
        account_id: account.id(),
        amount,
        returned_on: date("2026-03-10"),
        retry: None,
    }
}

async fn returned(
    kit: &Kit,
    actor: &Actor,
    request: GiveBackAdvanceRequest,
) -> Result<GiveBackAdvanceResponse, UseCaseError> {
    GiveBackAdvanceUseCase::new(kit.repositories.clone())
        .allowing_advances()
        .handle(actor, request)
        .await
}

async fn undo_return(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
) -> Result<ContractAdvanceLine, UseCaseError> {
    UndoReturnUseCase::new(kit.repositories.clone())
        .handle(
            actor,
            UndoReturnRequest {
                id,
                reason: REASON.to_string(),
            },
        )
        .await
}

fn return_of(line: &ContractAdvanceLine) -> Uuid {
    let entries = line.moves.iter().map(|used| &used.entry);
    let mut live = entries.filter(|entry| entry.is_return() && entry.is_live());
    live.next().unwrap().id
}

async fn cash(kit: &Kit, account: &Account) -> i64 {
    let accounts = &kit.repositories.accounts;
    let view = accounts.view(kit.company_id, account.id()).await.unwrap();
    view.unwrap().balance
}

#[tokio::test]
async fn what_is_left_goes_back_through_the_account_and_is_undone_with_its_entry() {
    for (kind, direction, moved) in [
        (ContractKind::Purchase, CashDirection::In, 300_000),
        (ContractKind::Sale, CashDirection::Out, -300_000),
    ] {
        let kit = Kit::new();
        let account = kit.account("Banco Exemplo", 5_000_000);
        let contract = contract_of(&kit, kind, Pricing::Fixed(12_000));
        save(&kit, &kit.owner(), request(&contract, &account, 1_000_000))
            .await
            .unwrap();
        let before = cash(&kit, &account).await;

        let saved = returned(
            &kit,
            &kit.owner(),
            return_request(&contract, &account, 300_000),
        )
        .await
        .unwrap()
        .data;

        assert_eq!(saved.balance(), 700_000);
        assert_eq!(cash(&kit, &account).await, before + moved);
        {
            let state = kit.store.state();
            let (paid, entry) = (&state.transactions[0], &state.transactions[1]);
            assert_eq!(entry.origin(), paid.origin());
            assert_eq!(
                (entry.direction(), entry.occurred_on()),
                (direction, date("2026-03-10"))
            );
            assert!(state.titles.is_empty());
        }

        let undone = undo_return(&kit, &kit.owner(), return_of(&saved))
            .await
            .unwrap();

        assert_eq!(undone.balance(), 1_000_000);
        assert_eq!(cash(&kit, &account).await, before);
        assert_eq!(balance(&kit, &contract).await, 1_000_000);
        assert!(kit.store.state().transactions[1].is_removed());
        assert_eq!(
            refusal(undo_return(&kit, &kit.owner(), return_of(&saved)).await),
            "contract_advance_return_reversed"
        );
    }
}

#[tokio::test]
async fn a_return_is_of_the_oldest_money_and_never_above_the_balance() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let title = delivered(&kit, &contract, 100, 2_000);
    for amount in [1_500, 500] {
        save(&kit, &kit.owner(), request(&contract, &account, amount))
            .await
            .unwrap();
    }
    deduct(&kit, &kit.owner(), &title, 1_000).await.unwrap();
    let give = async |amount| {
        returned(
            &kit,
            &kit.owner(),
            return_request(&contract, &account, amount),
        )
        .await
    };

    let above = told(give(1_001).await);
    let two = told(give(501).await);
    let none = told(give(0).await);

    assert_eq!(
        above,
        (
            "amount",
            "O valor passa do saldo do adiantamento.".to_string()
        )
    );
    assert_eq!(two.0, "amount");
    assert!(two.1.contains("que tem R$ 5,00 de saldo"), "{}", two.1);
    assert_eq!(none.0, "amount");
    assert_eq!(balance(&kit, &contract).await, 1_000);
    assert_eq!(kit.store.state().transactions.len(), 2);

    give(500).await.unwrap();
    give(500).await.unwrap();
    assert_eq!(balance(&kit, &contract).await, 0);
    assert_eq!(told(give(1).await).0, "amount");
}

#[tokio::test]
async fn closing_and_reopening_leave_the_balance_and_a_closed_contract_gives_it_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let other = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let list = async |actor: &Actor, left: &str| {
        ListContractsUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                actor,
                ListContractsRequest {
                    page: None,
                    per_page: None,
                    kind: None,
                    partner_id: None,
                    product_id: None,
                    harvest_id: None,
                    payment_modality: None,
                    status: None,
                    number: None,
                    broker_id: None,
                    signed: None,
                    complete: None,
                    advance_balance: Some(left.to_string()),
                },
            )
            .await
            .map(|found| {
                let found = found.data.iter().map(|view| view.contract.id());
                found.collect::<Vec<Uuid>>()
            })
    };

    CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            CloseContractRequest {
                id: contract.id(),
                charge: None,
            },
        )
        .await
        .unwrap();

    let owner = kit.owner();
    assert_eq!(balance(&kit, &contract).await, 1_000);
    assert_eq!(list(&owner, "true").await.unwrap(), [contract.id()]);
    assert_eq!(list(&owner, "false").await.unwrap(), [other.id()]);
    assert_eq!(refusal(list(&owner, "sim").await), "advance_balance");
    let blind = kit.member(&["contract:read"]);
    assert_eq!(refusal(list(&blind, "true").await), "forbidden");
    returned(&kit, &owner, return_request(&contract, &account, 400))
        .await
        .unwrap();

    ReopenContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            ReopenContractRequest {
                id: contract.id(),
                reason: "Ainda vai ter carga.".to_string(),
            },
        )
        .await
        .unwrap();

    assert_eq!(balance(&kit, &contract).await, 600);
    returned(&kit, &owner, return_request(&contract, &account, 600))
        .await
        .unwrap();
    assert!(list(&owner, "true").await.unwrap().is_empty());
}

#[tokio::test]
async fn a_closed_month_takes_no_return_and_undoes_none() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let send = || return_request(&contract, &account, 400);
    let saved = returned(&kit, &kit.owner(), send()).await.unwrap().data;
    kit.store
        .close_period(kit.company_id, account.id(), date("2026-03-01"));

    let again = returned(&kit, &kit.owner(), send()).await;
    let undone = undo_return(&kit, &kit.owner(), return_of(&saved)).await;

    assert_eq!(refusal(again), "period_closed");
    assert_eq!(refusal(undone), "period_closed");
    assert_eq!(balance(&kit, &contract).await, 600);
}

#[tokio::test]
async fn only_a_person_with_the_payments_permissions_returns_and_undoes() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let reads = ["contract:read", "title:read"];
    let settles = kit.member(&[reads[0], reads[1], "settlement:create"]);
    let deletes = kit.member(&[reads[0], reads[1], "settlement:delete"]);
    let key = Actor::integration(
        Some(Uuid::now_v7()),
        Uuid::now_v7(),
        kit.company_id,
        [reads[0], reads[1], "settlement:create", "settlement:delete"]
            .map(str::to_string)
            .into(),
    );
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());
    let stranger = Kit::new().owner();
    let send = || return_request(&contract, &account, 400);

    for actor in [&key, &assistant, &deletes] {
        assert_eq!(refusal(returned(&kit, actor, send()).await), "forbidden");
    }
    assert_eq!(
        refusal(returned(&kit, &stranger, send()).await),
        "not_found"
    );
    let saved = returned(&kit, &settles, send()).await.unwrap().data;
    let id = return_of(&saved);
    for actor in [&key, &assistant, &settles] {
        assert_eq!(refusal(undo_return(&kit, actor, id).await), "forbidden");
    }
    assert_eq!(refusal(undo_return(&kit, &stranger, id).await), "not_found");
    assert_eq!(refusal(undo_return(&kit, &deletes, id).await), "ok");
}

#[tokio::test]
async fn while_the_release_has_it_off_nothing_is_returned_and_what_was_is_undone() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let send = || return_request(&contract, &account, 400);
    let saved = returned(&kit, &kit.owner(), send()).await.unwrap().data;

    let off = GiveBackAdvanceUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), send())
        .await;

    assert_eq!(refusal(off), "contract_advance_unavailable");
    undo_return(&kit, &kit.owner(), return_of(&saved))
        .await
        .unwrap();
}

#[tokio::test]
async fn returning_twice_with_the_same_key_returns_once() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let actor = kit.owner();
    save(&kit, &actor, request(&contract, &account, 1_000))
        .await
        .unwrap();
    let key = Uuid::now_v7();
    let send = || GiveBackAdvanceRequest {
        retry: Some(RequestKey {
            key,
            request_hash: "a".repeat(64),
        }),
        ..return_request(&contract, &account, 400)
    };

    let first = returned(&kit, &actor, send()).await.unwrap();
    let again = returned(&kit, &actor, send()).await.unwrap();

    assert_eq!((first.replayed, again.replayed), (false, true));
    assert_eq!(again.data.balance(), 600);
    assert_eq!(kit.store.state().transactions.len(), 2);
}

#[tokio::test]
async fn a_return_goes_to_an_own_bank_or_cash_account_on_a_day_it_takes() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let tomorrow = GiveBackAdvanceRequest {
        returned_on: today() + Duration::days(1),
        ..return_request(&contract, &account, 400)
    };
    let elsewhere = GiveBackAdvanceRequest {
        account_id: Uuid::now_v7(),
        ..return_request(&contract, &account, 400)
    };
    let card = GiveBackAdvanceRequest {
        account_id: kit.card_account("Cartão Exemplo", 0).id(),
        ..return_request(&contract, &account, 400)
    };

    assert_eq!(
        refusal(returned(&kit, &kit.owner(), tomorrow).await),
        "returned_on"
    );
    assert_eq!(
        told(returned(&kit, &kit.owner(), card).await),
        (
            "account_id",
            "Escolha uma conta de banco ou caixa. Devolução não passa por cartão.".to_string()
        )
    );
    assert_eq!(
        refusal(returned(&kit, &kit.owner(), elsewhere).await),
        "not_found"
    );
    assert_eq!(kit.store.state().transactions.len(), 1);
}

#[tokio::test]
async fn a_return_is_not_before_the_advance_it_gives_back() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    save(&kit, &kit.owner(), request(&contract, &account, 1_000))
        .await
        .unwrap();
    let on = |day: &str| GiveBackAdvanceRequest {
        returned_on: date(day),
        ..return_request(&contract, &account, 400)
    };

    assert_eq!(
        told(returned(&kit, &kit.owner(), on("2026-02-04")).await),
        (
            "returned_on",
            "O adiantamento é de 05/02/2026, e a devolução não pode ser antes dele. Confira a data."
                .to_string()
        )
    );
    assert_eq!(kit.store.state().transactions.len(), 1);
    assert_eq!(
        refusal(returned(&kit, &kit.owner(), on("2026-02-05")).await),
        "ok"
    );
}

async fn plant(kit: &Kit, entry: &Transaction, planting: Uuid) -> &'static str {
    let version = kit
        .store
        .state()
        .transactions
        .iter()
        .find(|saved| saved.id() == entry.id())
        .unwrap()
        .version();
    refusal(
        UpdateTransactionUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                UpdateTransactionRequest {
                    id: entry.id(),
                    version,
                    direction: None,
                    amount: None,
                    occurred_on: None,
                    description: None,
                    account_id: None,
                    category_id: None,
                    planting_id: Some(Some(planting)),
                    from_account_id: None,
                    to_account_id: None,
                },
            )
            .await,
    )
}

#[tokio::test]
async fn the_entry_of_an_advance_or_of_its_return_is_no_cost_of_a_planting() {
    for (kind, entries) in [(ContractKind::Purchase, 1), (ContractKind::Sale, 2)] {
        let kit = Kit::new();
        let account = kit.account("Banco Exemplo", 10_000);
        let planting = kit.planting("Talhão 1", false);
        let contract = contract_of(&kit, kind, Pricing::Fixed(12_000));
        let advance = save(&kit, &kit.owner(), request(&contract, &account, 1_000))
            .await
            .unwrap()
            .advance;
        if kind == ContractKind::Sale {
            returned(
                &kit,
                &kit.owner(),
                return_request(&contract, &account, 1_000),
            )
            .await
            .unwrap();
        }
        let saved = kit.store.state().transactions.clone();
        assert_eq!(saved.len(), entries);
        let out = saved
            .iter()
            .find(|entry| entry.direction() == CashDirection::Out)
            .unwrap();

        assert_eq!(plant(&kit, out, planting).await, "planting_id");

        if kind == ContractKind::Purchase {
            assert_eq!(advance.transaction_id, out.id());
        }
        assert_eq!(kit.store.state().transactions, saved);
        let other = kit.manual_transaction(&account, CashDirection::Out, 500, "2026-01-10");
        assert_eq!(plant(&kit, &other, planting).await, "ok");
    }
}

#[tokio::test]
async fn an_entry_of_a_planting_is_linked_only_after_leaving_it() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let set_planting = |planting: Option<Uuid>| {
        kit.store
            .seed(|state| state.transactions[0].plant(planting).unwrap());
    };
    set_planting(Some(kit.planting("Talhão 1", false)));

    assert_eq!(
        told(link(&kit, &kit.owner(), &contract, entry.id()).await),
        (
            "transaction_not_linkable",
            "Este lançamento é de um talhão, e adiantamento de contrato não entra no custo de um talhão. Tire o talhão dele em Lançamentos e ligue de novo.".to_string()
        )
    );

    set_planting(None);
    assert_eq!(
        refusal(link(&kit, &kit.owner(), &contract, entry.id()).await),
        "ok"
    );
}

#[tokio::test]
async fn an_advance_and_the_entry_of_its_live_return_stay_until_it_is_undone() {
    let kit = Kit::new();
    let account = kit.account("Banco Exemplo", 0);
    let contract = purchase(&kit);
    let entry = kit.manual_transaction(&account, CashDirection::Out, 1_000, "2026-01-10");
    let line = link(&kit, &kit.owner(), &contract, entry.id())
        .await
        .unwrap();
    let saved = returned(
        &kit,
        &kit.owner(),
        return_request(&contract, &account, 1_000),
    )
    .await
    .unwrap()
    .data;
    let given = kit.store.state().transactions[1].clone();

    let removed = RemoveTransactionUseCase::new(kit.repositories.clone())
        .explaining(Some("Lancei duas vezes.".to_string()))
        .handle(&kit.owner(), RemoveTransactionRequest { id: given.id() })
        .await;

    assert_eq!(given.origin(), entry.origin());
    let (code, message) = told(removed);
    assert_eq!(code, "transaction_of_contract_advance");
    assert!(message.contains("Estorne a devolução no contrato."));
    assert_eq!(
        refusal(undo(&kit, &kit.owner(), &line.advance).await),
        "contract_advance_in_use"
    );
    undo_return(&kit, &kit.owner(), return_of(&saved))
        .await
        .unwrap();
    undo(&kit, &kit.owner(), &line.advance).await.unwrap();
}

/// Loads of these sacas on a contract a fixar with an advance, all priced by one fixation of
/// R$ 140,00: one bill for all of them.
async fn fixed(kit: &Kit, advanced: i64, loads: &[i64]) -> (Contract, Vec<Sale>, Title) {
    let account = kit.account("Banco Exemplo", 0);
    let contract = kit.contract(
        ContractKind::Sale,
        1_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    );
    let fixation = kit.fixation(&contract, 500, 14_000, "2026-03-01");
    save(kit, &kit.owner(), request(&contract, &account, advanced))
        .await
        .unwrap();
    let mut sales = Vec::new();
    for count in loads {
        let sale = kit.sale(kit.buyer, *count, "2026-03-10T15:00:00Z");
        sales.push(
            allocate(kit, &sale, &contract, sacks(*count))
                .await
                .unwrap(),
        );
    }
    let origin = TitleOrigin::Fixation(fixation.id());
    let titles = kit.store.live_titles();
    let title = titles.into_iter().find(|title| title.origin() == origin);
    (contract, sales, title.unwrap())
}

async fn may_undo_sale(kit: &Kit, sale: &Sale) -> Result<UndoAccounts, UseCaseError> {
    let targets = UndoTargets {
        movement_ids: vec![sale.movement_id()],
        ..UndoTargets::default()
    };
    check_undo(
        &kit.repositories,
        &*kit.fiscal_notes,
        &kit.owner(),
        &targets,
    )
    .await
}

fn sale_status(kit: &Kit, sale: &Sale) -> CommercialStatus {
    let state = kit.store.state();
    let mut sales = state.sales.iter();
    sales
        .find(|stored| stored.id() == sale.id())
        .unwrap()
        .status()
}

async fn undo_of_load(kit: &Kit, title: &Title, load: Option<Uuid>) -> Result<(), UseCaseError> {
    ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .of_load(load)
        .handle(
            &kit.owner(),
            ReverseOffsetRequest {
                id: offsets(kit)[0].0,
                reason: REASON.to_string(),
                version: bill(kit, title.id()).version(),
            },
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn a_fixations_bill_takes_the_deduction_and_more_when_a_load_makes_it_grow() {
    let kit = Kit::new();
    let (contract, _, title) = fixed(&kit, 8_000_000, &[300, 100]).await;
    assert_eq!(title.amount(), 5_600_000);

    let done = deduct(&kit, &kit.owner(), &title, 5_600_000).await.unwrap();

    assert_eq!((done.open_amount, done.balance), (0, 2_400_000));
    let later = kit.sale(kit.buyer, 100, "2026-03-12T15:00:00Z");
    allocate(&kit, &later, &contract, sacks(100)).await.unwrap();
    let shown = opened(&kit, &kit.owner(), &title).await.contract_advance;
    assert_eq!(shown.unwrap().available, 1_400_000);
    let view = page(&kit, &kit.owner(), &contract).await;
    let bills = view.open_bills.unwrap();
    assert_eq!(bills.len(), 1);
    assert_eq!(
        (bills[0].title_id, bills[0].load_on, bills[0].fixation),
        (title.id(), date("2026-03-01"), true)
    );
    let made = view.advances.unwrap()[0].moves[0].clone();
    assert_eq!(
        (made.load_on, made.fixation),
        (Some(date("2026-03-01")), true)
    );

    let (offset_id, _) = offsets(&kit)[0];
    give_back(&kit, &kit.owner(), offset_id).await.unwrap();
    assert_eq!(bill(&kit, title.id()).open_amount(), 7_000_000);
    assert_eq!(balance(&kit, &contract).await, 8_000_000);
}

#[tokio::test]
async fn a_load_leaves_a_fixations_bill_only_while_what_is_left_covers_the_deduction() {
    let kit = Kit::new();
    let (contract, sales, title) = fixed(&kit, 6_000_000, &[300, 200]).await;
    deduct(&kit, &kit.owner(), &title, 6_000_000).await.unwrap();

    let (code, message) = told(may_undo_sale(&kit, &sales[1]).await);

    assert_eq!(code, "title_has_settlements");
    assert!(message.ends_with(DEDUCTION_LIVE), "{message}");

    let (offset_id, _) = offsets(&kit)[0];
    give_back(&kit, &kit.owner(), offset_id).await.unwrap();
    deduct(&kit, &kit.owner(), &title, 4_000_000).await.unwrap();
    may_undo_sale(&kit, &sales[1]).await.unwrap();
    undone(&kit, None, sales[1].movement_id()).await;

    assert_eq!(sale_status(&kit, &sales[1]), CommercialStatus::Canceled);
    assert_eq!(bill(&kit, title.id()).open_amount(), 200_000);
    assert_eq!(balance(&kit, &contract).await, 2_000_000);
    let (_, message) = told(may_undo_sale(&kit, &sales[0]).await);
    assert!(message.ends_with(DEDUCTION_LIVE), "{message}");
}

#[tokio::test]
async fn a_load_undone_while_deducted_leaves_with_the_deduction_said_to_be_its_own() {
    let kit = Kit::new();
    let (_, sales, title) = fixed(&kit, 7_000_000, &[300, 200]).await;
    deduct(&kit, &kit.owner(), &title, 7_000_000).await.unwrap();
    undone(&kit, None, sales[1].movement_id()).await;
    assert_eq!(sale_status(&kit, &sales[1]), CommercialStatus::Reverted);

    let unsaid = undo_of_load(&kit, &title, None).await;
    assert_eq!(refusal(unsaid), "load_sale_id");
    undo_of_load(&kit, &title, Some(sales[1].id()))
        .await
        .unwrap();

    assert_eq!(sale_status(&kit, &sales[1]), CommercialStatus::Canceled);
    assert_eq!(bill(&kit, title.id()).open_amount(), 4_200_000);
}

#[tokio::test]
async fn a_fixation_whose_every_load_was_undone_takes_no_deduction() {
    let kit = Kit::new();
    let (contract, sales, title) = fixed(&kit, 3_000_000, &[200]).await;
    deduct(&kit, &kit.owner(), &title, 1_000_000).await.unwrap();
    undone(&kit, None, sales[0].movement_id()).await;
    assert_eq!(sale_status(&kit, &sales[0]), CommercialStatus::Reverted);

    let refused = deduct(&kit, &kit.owner(), &title, 1_000_000).await;

    assert_eq!(refusal(refused), "contract_advance_bill_undone");
    let shown = opened(&kit, &kit.owner(), &title).await;
    assert_eq!(shown.contract_advance, None);
    let view = page(&kit, &kit.owner(), &contract).await;
    assert_eq!(view.open_bills, Some(Vec::new()));
}

#[tokio::test]
async fn a_fixation_says_what_was_deducted_only_to_who_reads_contracts_and_titles() {
    let kit = Kit::new();
    let (_, _, title) = fixed(&kit, 1_000_000, &[100]).await;
    deduct(&kit, &kit.owner(), &title, 1_000_000).await.unwrap();
    let TitleOrigin::Fixation(id) = title.origin() else {
        panic!("not a fixation's bill");
    };
    let seen = async |granted: &[&str]| {
        let labels = GetFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.member(granted), GetFixationRequest { id })
            .await
            .unwrap()
            .labels;
        (labels.reads_title_money(), labels.advance_share(title.id()))
    };

    assert_eq!(seen(&["fixation:read"]).await, (false, 0));
    assert_eq!(seen(&["fixation:read", "title:read"]).await, (true, 0));
    assert_eq!(
        seen(&["fixation:read", "title:read", "contract:read"]).await,
        (true, 1_000_000)
    );
}
