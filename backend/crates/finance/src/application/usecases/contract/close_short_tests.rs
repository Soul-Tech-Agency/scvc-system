use shared_kernel::events::ActionPerformed;
use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::close::{CloseContractRequest, CloseContractUseCase, ShortfallChargeInput};
use super::figures::ContractView;
use super::reopen::{ReopenContractRequest, ReopenContractUseCase};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::fixtures::{
    Kit, assert_typed_text_sits_on_personal_paths, date, sacks,
};
use crate::application::usecases::not_charged::origin_guard::testing::not_charge;
use crate::application::usecases::purchase::ContractInput;
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::shareholder::get_position::{
    GetShareholderPositionRequest, GetShareholderPositionUseCase, ShareholderPosition,
};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::settings::Settings;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::{first_of_month, today};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::contract_shortfall::{ContractShortfall, ShortfallDebtor};
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::system_category::SystemCategory;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::{TitleOrigin, TitleOriginKind};

const PRICE: Pricing = Pricing::Fixed(11_000);

/// The example of the spec: 1.000 sc, contract 004/2026.
fn purchase(kit: &Kit, pricing: Pricing) -> Contract {
    let (modality, term_days) = if pricing.is_to_be_fixed() {
        (PaymentModality::OnFixation, Some(0))
    } else {
        (PaymentModality::OnDelivery, None)
    };
    let contract = kit.contract(
        ContractKind::Purchase,
        1_000,
        pricing,
        modality,
        term_days,
        None,
    );
    kit.numbered(contract, "004/2026")
}

fn lousa(kit: &Kit, price: i64) {
    kit.board_price(kit.soybean.id, "2026-03-01T11:00:00Z", price);
}

async fn receive(kit: &Kit, contract_id: Uuid, count: i64) {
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
                quantity: sacks(count),
                purchased_on: date("2026-03-10"),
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
        .unwrap();
}

fn charge(amount: i64) -> Option<ShortfallChargeInput> {
    Some(ShortfallChargeInput {
        amount,
        due_on: today(),
    })
}

async fn close(
    kit: &Kit,
    actor: &Actor,
    id: Uuid,
    charge: Option<ShortfallChargeInput>,
) -> Result<ContractView, UseCaseError> {
    CloseContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(actor, CloseContractRequest { id, charge })
        .await
        .map(|response| response.data)
}

fn charges(kit: &Kit) -> Vec<Title> {
    kit.store
        .live_titles()
        .into_iter()
        .filter(|title| title.origin().kind() == TitleOriginKind::ContractShortfall)
        .collect()
}

fn refusal(result: Result<ContractView, UseCaseError>) -> (&'static str, String) {
    match result {
        Err(UseCaseError::Domain(DomainError::Invalid { field, message })) => (field, message),
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_purchase_closed_short_with_the_charge_creates_one_receivable_from_the_producer() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;

    let closed = close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();
    let again = close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();

    let title = charges(&kit).remove(0);
    assert_eq!(charges(&kit).len(), 1);
    assert_eq!(title.kind(), TitleKind::Receivable);
    assert_eq!(title.partner_id(), Some(kit.producer));
    assert_eq!(
        title.origin(),
        TitleOrigin::ContractShortfall(contract.id())
    );
    assert_eq!(title.amount(), 400_000);
    assert_eq!(title.installments()[0].due_on(), today());
    assert_eq!(
        title.description(),
        "Diferença do contrato de compra 004/2026: 300,00 sc não entregues"
    );
    let category = kit
        .store
        .state()
        .categories
        .iter()
        .find(|category| category.id() == title.category_id())
        .and_then(|category| category.system_key());
    assert_eq!(category, Some(SystemCategory::ContractShortfallReceivable));
    assert!(!closed.contract.is_open());
    assert_eq!(
        closed.contract.shortfall(),
        Some(ContractShortfall {
            owed_by: ShortfallDebtor::Partner,
            quantity: sacks(300),
            contract_price: Some(11_000),
            board_price: Some(12_500),
            suggested_amount: Some(450_000),
            amount: 400_000,
        })
    );
    assert_eq!(closed.shortfall_title_id, Some(title.id()));
    assert_eq!(again.contract.shortfall(), closed.contract.shortfall());
    let action = kit.store.actions().pop().unwrap();
    let after = action.after.unwrap();
    assert_eq!(action.action, "finance.contract.close");
    assert_eq!(after["shortfall"]["amount"], 400_000);
    assert_eq!(after["shortfall_title_id"], title.id().to_string());
}

#[tokio::test]
async fn closing_short_without_the_charge_creates_nothing_and_it_is_not_charged_later() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);

    let closed = close(&kit, &kit.owner(), contract.id(), None)
        .await
        .unwrap();
    let later = close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();

    assert!(!closed.contract.is_open());
    assert_eq!(closed.contract.shortfall(), None);
    assert_eq!(later.contract.shortfall(), None);
    assert!(charges(&kit).is_empty());
}

#[tokio::test]
async fn without_a_lousa_above_the_price_nothing_is_suggested_and_the_typed_amount_is_charged() {
    for (pricing, board_price) in [
        (PRICE, None),
        (PRICE, Some(11_000)),
        (PRICE, Some(9_000)),
        (Pricing::ToBeFixed, Some(12_500)),
    ] {
        let kit = Kit::new();
        if let Some(price) = board_price {
            lousa(&kit, price);
        }
        let contract = purchase(&kit, pricing);

        let shortfall = close(&kit, &kit.owner(), contract.id(), charge(1))
            .await
            .unwrap()
            .contract
            .shortfall()
            .unwrap();

        assert_eq!(shortfall.suggested_amount, None);
        assert_eq!(shortfall.board_price, board_price);
        assert_eq!(shortfall.contract_price, pricing.price_per_sack());
        assert_eq!(charges(&kit)[0].amount(), 1);
    }
}

#[tokio::test]
async fn a_charge_that_cannot_be_made_leaves_the_contract_open_and_saves_nothing() {
    let kit = Kit::new();
    let complete = purchase(&kit, PRICE);
    receive(&kit, complete.id(), 1_000).await;
    let short = purchase(&kit, PRICE);
    let at_the_lousa = purchase(&kit, Pricing::ToBeFixed).by_value(10_000_000);
    let at_the_lousa = kit.numbered(at_the_lousa, "005/2026");
    let sold = kit.contract(
        ContractKind::Sale,
        1_000,
        PRICE,
        PaymentModality::OnDelivery,
        None,
        None,
    );
    let commits = kit.store.commits();
    let overdue = Some(ShortfallChargeInput {
        amount: 1,
        due_on: today().pred_opt().unwrap(),
    });
    let nothing = "O contrato não tem diferença a cobrar.";

    for (id, charge, field, message) in [
        (complete.id(), charge(1), "charge", nothing),
        (at_the_lousa.id(), charge(1), "charge", nothing),
        (
            short.id(),
            charge(0),
            "charge.amount",
            "Informe um valor maior que zero.",
        ),
        (
            short.id(),
            charge(-1),
            "charge.amount",
            "Informe um valor maior que zero.",
        ),
        (
            short.id(),
            overdue,
            "charge.due_on",
            "O vencimento não pode ser antes de hoje.",
        ),
        (
            sold.id(),
            charge(1),
            "contract_shortfall_unavailable",
            "A diferença de um contrato de venda ainda não pode ser cobrada aqui.",
        ),
    ] {
        let refused = refusal(close(&kit, &kit.owner(), id, charge).await);

        assert_eq!(refused, (field, message.to_string()));
    }
    assert_eq!(kit.store.commits(), commits);
    assert!(kit.store.state().contracts.iter().all(Contract::is_open));
    assert!(charges(&kit).is_empty());
}

#[tokio::test]
async fn the_charge_also_needs_title_create_and_only_title_read_sees_its_account() {
    let kit = Kit::new();
    let contract = purchase(&kit, PRICE);
    let foreign = kit.contract_of_another_company(ContractKind::Purchase, None);

    assert!(matches!(
        close(
            &kit,
            &kit.member(&["contract:update"]),
            contract.id(),
            charge(1)
        )
        .await,
        Err(UseCaseError::Forbidden("title:create"))
    ));
    assert!(matches!(
        close(&kit, &kit.owner(), foreign.id(), charge(1)).await,
        Err(UseCaseError::NotFound("contract"))
    ));
    assert_eq!(kit.store.commits(), 0);

    let creator = kit.member(&["contract:update", "title:create"]);
    let closed = close(&kit, &creator, contract.id(), charge(1))
        .await
        .unwrap();

    assert!(closed.contract.shortfall().is_some());
    assert_eq!(closed.shortfall_title_id, None);
    assert_eq!(charges(&kit).len(), 1);
}

#[tokio::test]
async fn the_assistant_closes_without_a_charge_only() {
    let kit = Kit::new();
    let contract = purchase(&kit, PRICE);
    let assistant = kit.owner().with_assistant_connection(Uuid::now_v7());

    let refused = close(&kit, &assistant, contract.id(), charge(1)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Forbidden("title:create"))
    ));
    assert_eq!(kit.store.commits(), 0);

    let closed = close(&kit, &assistant, contract.id(), None).await.unwrap();

    assert!(!closed.contract.is_open());
    assert!(charges(&kit).is_empty());
}

#[tokio::test]
async fn a_charged_contract_is_never_saved_as_open() {
    let kit = Kit::new();
    let contract = purchase(&kit, PRICE);
    close(&kit, &kit.owner(), contract.id(), charge(1))
        .await
        .unwrap();
    let mut changes = Changes::audited(ActionPerformed::new(
        &kit.owner(),
        "finance.test",
        "contract",
        contract.id(),
    ));
    changes
        .contracts
        .push(Stored::Changed(contract.next_version()));

    let saved = kit.repositories.unit_of_work.commit(changes).await;

    assert!(matches!(saved, Err(RepositoryError::Conflict(_))));
    assert!(kit.store.state().contracts[0].shortfall().is_some());
}

#[tokio::test]
async fn by_value_the_missing_sacas_are_what_the_value_left_buys_at_the_fixed_price() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, Pricing::Fixed(11_800)).by_value(6_400_000);
    let contract = kit.numbered(contract, "004/2026");

    let shortfall = close(&kit, &kit.owner(), contract.id(), charge(379_661))
        .await
        .unwrap()
        .contract
        .shortfall()
        .unwrap();

    assert_eq!(shortfall.quantity, 32_542_373);
    assert_eq!(shortfall.suggested_amount, Some(379_661));
    assert_eq!(
        charges(&kit)[0].description(),
        "Diferença do contrato de compra 004/2026: 542,37 sc não entregues"
    );
}

fn shareholders(kit: &Kit, ids: Vec<Uuid>) {
    let mut settings = Settings::defaults(kit.company_id);
    settings.set_shareholders(ids);
    kit.store.seed(|state| state.settings = vec![settings]);
}

async fn position(kit: &Kit) -> Result<ShareholderPosition, UseCaseError> {
    GetShareholderPositionUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        std::sync::Arc::new(
            crate::application::ports::fakes::owner_directory::FakeOwnerDirectory::default(),
        ),
    )
    .handle(
        &kit.owner(),
        GetShareholderPositionRequest {
            partner_id: kit.producer,
        },
    )
    .await
    .map(|response| response.data)
}

#[tokio::test]
async fn the_charge_is_in_the_position_only_while_the_producer_is_a_socio() {
    let kit = Kit::new();
    let contract = purchase(&kit, PRICE);
    close(&kit, &kit.owner(), contract.id(), charge(450_000))
        .await
        .unwrap();
    let not_a_socio = position(&kit).await;

    shareholders(&kit, vec![kit.producer]);
    let socio = position(&kit).await.unwrap().detail;
    not_charge(&kit, &charges(&kit)[0], 100_000).await;
    kit.pay(&charges(&kit)[0], 50_000);
    let settled = position(&kit).await.unwrap().detail;
    shareholders(&kit, Vec::new());
    let left = position(&kit).await;

    assert!(matches!(
        not_a_socio,
        Err(UseCaseError::NotFound("partner"))
    ));
    assert_eq!(socio.open_receivables.items.len(), 1);
    assert_eq!(
        socio.open_receivables.items[0].origin,
        TitleOriginKind::ContractShortfall
    );
    assert_eq!(socio.totals.shareholder_owes, 450_000);
    assert_eq!(settled.totals.shareholder_owes, 300_000);
    assert!(matches!(left, Err(UseCaseError::NotFound("partner"))));
    assert_eq!(charges(&kit)[0].open_amount(), 300_000);
}

async fn reopen(kit: &Kit, actor: &Actor, id: Uuid) -> Result<ContractView, UseCaseError> {
    ReopenContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            actor,
            ReopenContractRequest {
                id,
                reason: "Encerrado por engano.".to_string(),
            },
        )
        .await
        .map(|response| response.data)
}

#[tokio::test]
async fn the_owner_reopens_and_the_unpaid_charge_stays_as_reversed() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;
    close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();

    let member = reopen(&kit, &kit.member(&["contract:update"]), contract.id()).await;
    let owner = kit.owner();
    let reopened = reopen(&kit, &owner, contract.id()).await.unwrap();

    assert!(matches!(member, Err(UseCaseError::Forbidden("owner"))));
    assert!(reopened.contract.closed_at().is_none());
    assert!(reopened.contract.shortfall().is_none());
    let [charge_kept]: [Title; 1] = charges(&kit).try_into().unwrap();
    assert!(charge_kept.is_reversed());
    assert_eq!(charge_kept.open_amount(), 0);
    assert_eq!(charge_kept.amount(), 400_000);
    let reversal = kit.store.state().offsets[0].clone();
    assert_eq!(
        reversal.reason_code(),
        Some(ReversalReason::ContractReopened)
    );
    assert_eq!(reversal.reason(), Some("Contrato reaberto"));
    assert_eq!(reversal.created_by(), owner.user_id());
    let actions = kit.store.actions();
    let reopening = actions
        .iter()
        .find(|action| action.action == "finance.contract.reopen")
        .unwrap();
    assert_typed_text_sits_on_personal_paths(reopening, &["Encerrado por engano."]);
    assert_eq!(reopening.read_permission.as_deref(), Some("contract:read"));
}

#[tokio::test]
async fn a_reopened_contract_is_charged_again_in_a_new_account() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;
    for amount in [400_000, 300_000] {
        close(&kit, &kit.owner(), contract.id(), charge(amount))
            .await
            .unwrap();
        if amount == 400_000 {
            reopen(&kit, &kit.owner(), contract.id()).await.unwrap();
        }
    }

    let found: Vec<_> = charges(&kit)
        .iter()
        .map(|title| (title.amount(), title.is_reversed()))
        .collect();
    assert_eq!(found, [(400_000, true), (300_000, false)]);
    let [first, second]: [Title; 2] = charges(&kit).try_into().unwrap();
    assert_eq!(second.origin_seq(), first.origin_seq() + 1);
}

#[tokio::test]
async fn a_closed_month_keeps_the_charge_due_in_it_and_takes_no_new_one() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;
    let closed = first_of_month(today());
    let refused = |result: Result<ContractView, UseCaseError>| matches!(result, Err(UseCaseError::PeriodClosed { month, .. }) if month == closed);

    kit.store.close_month(kit.company_id, closed);
    assert!(refused(
        close(&kit, &kit.owner(), contract.id(), charge(400_000)).await
    ));
    assert!(charges(&kit).is_empty());

    kit.store.seed(|state| state.month_closes.clear());
    close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();
    kit.store.close_month(kit.company_id, closed);
    assert!(refused(reopen(&kit, &kit.owner(), contract.id()).await));
    assert_eq!(charges(&kit).len(), 1);
}

#[tokio::test]
async fn a_contract_whose_charge_was_paid_stays_closed() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;
    close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();
    kit.pay(&charges(&kit)[0], 100);

    let refused = reopen(&kit, &kit.owner(), contract.id()).await;

    let (code, message) = refusal(refused);
    assert_eq!(code, "contract_shortfall_paid");
    assert!(message.contains("Estorne o pagamento"), "{message}");
    assert_eq!(charges(&kit).len(), 1);
}

#[tokio::test]
async fn a_contract_whose_charge_was_partly_not_charged_stays_closed() {
    let kit = Kit::new();
    lousa(&kit, 12_500);
    let contract = purchase(&kit, PRICE);
    receive(&kit, contract.id(), 700).await;
    close(&kit, &kit.owner(), contract.id(), charge(400_000))
        .await
        .unwrap();
    not_charge(&kit, &charges(&kit)[0], 100_000).await;
    let commits = kit.store.commits();

    let refused = reopen(&kit, &kit.owner(), contract.id()).await;

    let (code, message) = refusal(refused);
    assert_eq!(code, "contract_shortfall_paid");
    assert!(message.contains("a baixa"), "{message}");
    assert_eq!(kit.store.commits(), commits);
    let [kept]: [Title; 1] = charges(&kit).try_into().unwrap();
    assert!(!kept.is_reversed());
    assert_eq!(kept.open_amount(), 300_000);
}
