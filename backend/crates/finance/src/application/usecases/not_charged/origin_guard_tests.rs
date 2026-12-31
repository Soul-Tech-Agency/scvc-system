use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::origin_guard::testing::{assert_refused_for_not_charged, not_charge};
use super::origin_guard::{NOT_CHARGED_LIVE, settled_refusal};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::enterprise::entities::title::{Title, title_has_settlements};
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::producer_note::ProducerNote;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

fn stored_title(kit: &Kit, id: Uuid) -> Title {
    kit.store
        .titles()
        .into_iter()
        .find(|title| title.id() == id)
        .unwrap()
}

fn title_of(kit: &Kit, origin: TitleOrigin) -> Title {
    kit.store
        .live_titles()
        .into_iter()
        .find(|title| title.origin() == origin)
        .unwrap()
}

fn assert_message(result: Result<impl std::fmt::Debug, UseCaseError>, code: &str, message: &str) {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule {
            code: found,
            message: text,
        })) => {
            assert_eq!(found, code);
            assert_eq!(text, message);
        }
        other => panic!("expected {code}, got {other:?}"),
    }
}

#[tokio::test]
async fn a_title_with_a_live_not_charged_answers_the_not_charged_text() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;

    let refusal = settled_refusal(
        &kit.repositories,
        kit.company_id,
        &[title.id()],
        title_has_settlements(),
    )
    .await;

    assert_refused_for_not_charged(Err::<(), _>(refusal));
}

#[tokio::test]
async fn a_title_settled_with_money_keeps_the_settlements_text() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    kit.pay(&title, 400);

    let refusal = settled_refusal(
        &kit.repositories,
        kit.company_id,
        &[title.id()],
        title_has_settlements(),
    )
    .await;

    assert_message(
        Err::<(), _>(refusal),
        "title_has_settlements",
        "A conta já tem baixas. Estorne as baixas antes.",
    );
}

#[tokio::test]
async fn a_reversed_not_charged_no_longer_changes_the_text() {
    use super::reverse::{ReverseOffsetRequest, ReverseOffsetUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    let saved = not_charge(&kit, &title, 400).await;
    let offset_id = kit.store.state().offsets[0].id();
    ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ReverseOffsetRequest {
                id: offset_id,
                reason: "Lançado por engano.".to_string(),
                version: saved.version(),
            },
        )
        .await
        .unwrap();
    kit.pay(&stored_title(&kit, title.id()), 100);

    let refusal = settled_refusal(
        &kit.repositories,
        kit.company_id,
        &[title.id()],
        title_has_settlements(),
    )
    .await;

    assert_message(
        Err::<(), _>(refusal),
        "title_has_settlements",
        "A conta já tem baixas. Estorne as baixas antes.",
    );
}

#[tokio::test]
async fn another_refusal_is_kept_even_with_a_live_not_charged() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;

    let refusal = settled_refusal(
        &kit.repositories,
        kit.company_id,
        &[title.id()],
        DomainError::Rule {
            code: "title_generated",
            message: "Outra recusa.".to_string(),
        },
    )
    .await;

    assert_message(Err::<(), _>(refusal), "title_generated", "Outra recusa.");
}

#[tokio::test]
async fn another_companys_not_charged_is_not_seen() {
    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;

    assert!(
        !kit.repositories
            .settlements
            .has_live_not_charged(Uuid::now_v7(), &[title.id()])
            .await
            .unwrap()
    );
    assert!(
        kit.repositories
            .settlements
            .has_live_not_charged(kit.company_id, &[title.id()])
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn removing_a_manual_title_with_a_live_not_charged_is_refused() {
    use crate::application::usecases::title::remove::{RemoveTitleRequest, RemoveTitleUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;
    let commits = kit.store.commits();

    let result = RemoveTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), RemoveTitleRequest { id: title.id() })
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn purging_a_manual_title_with_a_live_not_charged_is_refused() {
    use crate::application::usecases::title::purge::{PurgeTitleRequest, PurgeTitleUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;
    let commits = kit.store.commits();

    let result = PurgeTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(&kit.owner(), PurgeTitleRequest { id: title.id() })
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn changing_the_installments_of_a_title_with_a_live_not_charged_is_refused() {
    use crate::application::usecases::title::InstallmentInput;
    use crate::application::usecases::title::update::{UpdateTitleRequest, UpdateTitleUseCase};

    let kit = Kit::new();
    let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
    not_charge(&kit, &title, 400).await;
    let commits = kit.store.commits();

    let result = UpdateTitleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateTitleRequest {
                id: title.id(),
                version: None,
                description: None,
                category_id: None,
                installments: Some(vec![InstallmentInput {
                    due_on: date("2026-04-10"),
                    amount: 300,
                }]),
                planting_id: None,
                machine_id: None,
                partner_id: None,
            },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

async fn not_charged_withdrawal(kit: &Kit) -> crate::enterprise::entities::withdrawal::Withdrawal {
    use crate::application::usecases::withdrawal::update::{
        UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
    };

    let withdrawal = kit.withdrawal(300, "2026-03-10T15:00:00Z");
    UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateWithdrawalRequest {
                id: withdrawal.id(),
                fee_per_sack: Some(350),
            },
        )
        .await
        .unwrap();
    let title = title_of(kit, TitleOrigin::Withdrawal(withdrawal.id()));
    not_charge(kit, &title, 1_000).await;
    withdrawal
}

#[tokio::test]
async fn canceling_a_withdrawal_whose_fee_has_a_live_not_charged_is_refused() {
    use crate::application::usecases::withdrawal::cancel::{
        CancelWithdrawalRequest, CancelWithdrawalUseCase,
    };

    let kit = Kit::new();
    let withdrawal = not_charged_withdrawal(&kit).await;
    let commits = kit.store.commits();

    let result = CancelWithdrawalUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            CancelWithdrawalRequest {
                id: withdrawal.id(),
            },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn changing_the_fee_of_a_withdrawal_with_a_live_not_charged_is_refused() {
    use crate::application::usecases::withdrawal::update::{
        UpdateWithdrawalRequest, UpdateWithdrawalUseCase,
    };

    let kit = Kit::new();
    let withdrawal = not_charged_withdrawal(&kit).await;
    let commits = kit.store.commits();

    let result = UpdateWithdrawalUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateWithdrawalRequest {
                id: withdrawal.id(),
                fee_per_sack: Some(200),
            },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn removing_a_freight_whose_payable_has_a_live_creditor_forgiveness_is_refused() {
    use crate::application::usecases::freight::remove::{
        RemoveFreightRequest, RemoveFreightUseCase,
    };

    let kit = Kit::new();
    let freight = kit.freight(true);
    let title = title_of(&kit, TitleOrigin::Freight(freight.id()));
    not_charge(&kit, &title, 1).await;
    let commits = kit.store.commits();

    let result = RemoveFreightUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), RemoveFreightRequest { id: freight.id() })
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn removing_a_fixation_whose_receivable_has_a_live_not_charged_is_refused() {
    use crate::application::usecases::fixation::remove::{
        RemoveFixationRequest, RemoveFixationUseCase,
    };
    use crate::enterprise::entities::title::{InstallmentDraft, TitleDraft};

    let kit = Kit::new();
    let contract = kit.contract(
        ContractKind::Sale,
        1_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        None,
        None,
    );
    let fixation = kit.fixation(&contract, 100, 13_000, "2026-03-10");
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Fixação",
        category_id: kit.income().id(),
        origin: TitleOrigin::Fixation(fixation.id()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-04-10"),
            amount: 9_000,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    not_charge(&kit, &title, 9_000).await;
    let commits = kit.store.commits();

    let result = RemoveFixationUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &kit.owner(),
        RemoveFixationRequest {
            id: fixation.id(),
            reason: None,
        },
    )
    .await
    .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn reversing_a_service_statement_whose_receivable_has_a_live_not_charged_is_refused() {
    use crate::application::usecases::service_contract::fixtures::{linked, registered, ticket};
    use crate::application::usecases::service_statement::fixtures::confirmed;
    use crate::application::usecases::service_statement::reverse::{
        ReverseServiceStatementRequest, ReverseServiceStatementUseCase,
    };

    let kit = Kit::new();
    let contract = registered(&kit).await;
    let ticket = ticket(&kit);
    linked(&kit, &contract, &ticket);
    let statement = confirmed(&kit, &contract, &[ticket.id]).await;
    let title = title_of(&kit, TitleOrigin::ServiceStatement(statement.id()));
    not_charge(&kit, &title, 1).await;
    let commits = kit.store.commits();

    let result = ReverseServiceStatementUseCase::new(kit.repositories.clone())
        .handle(
            &kit.owner(),
            ReverseServiceStatementRequest { id: statement.id() },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

async fn sale_priced_by_a_not_charged_fixation(
    kit: &Kit,
) -> crate::enterprise::entities::sale::Sale {
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};

    let sale = kit.sale(kit.buyer, 900, "2026-03-12T15:00:00Z");
    let contract = kit.contract(
        ContractKind::Sale,
        2_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        Some(5),
        None,
    );
    let fixation = kit.fixation(&contract, 600, 13_000, "2026-03-10");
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
    let title = title_of(kit, TitleOrigin::Fixation(fixation.id()));
    not_charge(kit, &title, 1_000).await;
    sale
}

#[tokio::test]
async fn canceling_a_sale_whose_fixation_receivable_has_a_live_not_charged_is_refused() {
    use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};

    let kit = Kit::new();
    let sale = sale_priced_by_a_not_charged_fixation(&kit).await;
    let commits = kit.store.commits();

    let result = CancelSaleUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn repricing_a_whole_load_whose_fixation_receivable_has_a_live_not_charged_is_refused_with_its_text()
 {
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};

    let kit = Kit::new();
    let sale = sale_priced_by_a_not_charged_fixation(&kit).await;
    let commits = kit.store.commits();

    let result = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack: Some(14_000),
                contract_id: None,
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .map(|_| ());

    match result {
        Err(UseCaseError::Detailed(detailed)) => {
            assert_eq!(detailed.code, "title_has_settlements");
            assert_eq!(detailed.message, NOT_CHARGED_LIVE);
            assert!(detailed.title_id.is_some());
        }
        other => panic!("expected title_has_settlements, got {other:?}"),
    }
    assert_eq!(kit.store.commits(), commits);
}

#[tokio::test]
async fn changing_a_purchase_whose_payable_has_a_live_creditor_forgiveness_is_refused() {
    use crate::application::usecases::purchase::SpotPriceInput;
    use crate::application::usecases::purchase::register::{
        RegisterPurchaseRequest, RegisterPurchaseUseCase,
    };
    use crate::application::usecases::purchase::update::{
        UpdatePurchaseRequest, UpdatePurchaseUseCase,
    };

    let kit = Kit::new();
    kit.stock.set(
        kit.company_id,
        kit.soybean.id,
        Some(kit.producer),
        Some(kit.harvest.id),
        sacks(5_000),
    );
    kit.board_price(kit.soybean.id, "2026-01-01T11:00:00Z", 6_000);
    kit.withholding_tax("Funrural", 163, true);
    let purchase = RegisterPurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterPurchaseRequest {
                farm: false,
                retry: None,
                producer_id: kit.producer,
                product_id: kit.soybean.id,
                harvest_id: Some(kit.harvest.id),
                quantity: sacks(500),
                purchased_on: date("2026-03-10"),
                purchased_at: None,
                spot_price: Some(SpotPriceInput {
                    board_price_id: None,
                    premium: None,
                }),
                contract: None,
                producer_note: Some(ProducerNote::WithNote),
                withholding_tax_ids: None,
                withholding_reason: None,
                installments: None,
            },
        )
        .await
        .unwrap()
        .data;
    not_charge(&kit, &kit.payable_of(purchase.id()), 1_000).await;
    let commits = kit.store.commits();

    let result = UpdatePurchaseUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdatePurchaseRequest {
                id: purchase.id(),
                withholding_tax_ids: Some(vec![]),
                withholding_reason: Some("Produtor isento por liminar".to_string()),
                ..UpdatePurchaseRequest::default()
            },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

#[test]
fn the_not_charged_text_is_the_approved_one() {
    assert_eq!(NOT_CHARGED_LIVE, "Estorne o Não cobrado antes.");
}

#[tokio::test]
async fn changing_the_value_of_a_freight_whose_payable_has_a_live_creditor_forgiveness_is_refused()
{
    use crate::application::usecases::freight::PaymentInput;
    use crate::application::usecases::freight::update::{
        UpdateFreightRequest, UpdateFreightUseCase,
    };

    let kit = Kit::new();
    let freight = kit.freight(true);
    let title = title_of(&kit, TitleOrigin::Freight(freight.id()));
    not_charge(&kit, &title, 1).await;
    let commits = kit.store.commits();

    let result = UpdateFreightUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateFreightRequest {
                id: freight.id(),
                carrier_id: None,
                terms: None,
                company_pays: None,
                payment: Some(Some(PaymentInput {
                    method: "fixed".to_string(),
                    rate: 90_000,
                    measure: None,
                    due_on: date("2026-05-10"),
                })),
                informed_value: None,
            },
        )
        .await
        .map(|_| ());

    assert_refused_for_not_charged(result);
    assert_eq!(kit.store.commits(), commits);
}

async fn allocate_to(kit: &Kit, sale: Uuid, contract: Uuid) {
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};

    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract),
                due_on: None,
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn a_sale_blocked_by_a_paid_fixation_keeps_the_settlements_text_when_another_has_a_not_charged()
 {
    use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};

    let kit = Kit::new();
    let contract = kit.contract(
        ContractKind::Sale,
        5_000,
        Pricing::ToBeFixed,
        PaymentModality::OnFixation,
        Some(5),
        None,
    );
    let shared = kit.fixation(&contract, 600, 13_000, "2026-03-10");
    let earlier = kit.sale(kit.buyer, 300, "2026-03-11T15:00:00Z");
    allocate_to(&kit, earlier.id(), contract.id()).await;
    let only = kit.fixation(&contract, 300, 13_000, "2026-03-01");
    let sale = kit.sale(kit.buyer, 1_000, "2026-03-12T15:00:00Z");
    allocate_to(&kit, sale.id(), contract.id()).await;
    let shared_title = title_of(&kit, TitleOrigin::Fixation(shared.id()));
    let only_title = title_of(&kit, TitleOrigin::Fixation(only.id()));
    assert!(shared_title.amount() > 3_900_000);
    not_charge(&kit, &shared_title, 1_000).await;
    kit.pay(&only_title, 100);
    let commits = kit.store.commits();

    let result = CancelSaleUseCase::new(kit.repositories.clone())
        .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
        .await
        .map(|_| ());

    assert_message(
        result,
        "title_has_settlements",
        "A conta já tem baixas. Estorne as baixas antes.",
    );
    assert_eq!(kit.store.commits(), commits);
}

mod b_int {
    use shared_kernel::{Detailed, DetailedStatus};

    use super::*;
    use crate::application::usecases::sale::reallocation::LineRequest;
    use crate::application::usecases::sale::set_allocations::{
        SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
    };
    use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
    use crate::enterprise::entities::contract::Contract;
    use crate::enterprise::entities::sale::Sale;
    use crate::enterprise::value_objects::commission_rate::CommissionRate;
    use crate::enterprise::value_objects::commission_status::CommissionStatus;

    fn fixed(kit: &Kit) -> Contract {
        kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::Fixed(12_000),
            PaymentModality::OnDelivery,
            None,
            None,
        )
    }

    async fn set(kit: &Kit, sale: &Sale, lines: &[(&Contract, i64)]) -> Result<Sale, UseCaseError> {
        SetSaleAllocationsUseCase::new(
            kit.repositories.clone(),
            kit.ports.clone(),
            kit.fiscal_notes.clone(),
        )
        .handle(
            &kit.owner(),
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
                confirm_end_allocations: false,
                correction: None,
            },
        )
        .await
        .map(|response| response.data)
    }

    async fn patch(kit: &Kit, request: UpdateSaleRequest) -> Result<Sale, UseCaseError> {
        UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(&kit.owner(), request)
            .await
            .map(|response| response.data)
    }

    fn patch_of(sale: &Sale) -> UpdateSaleRequest {
        UpdateSaleRequest {
            id: sale.id(),
            buyer_id: None,
            price_per_sack: None,
            contract_id: None,
            version: Some(sale.version()),
            confirm_end_allocations: Some(true),
            confirm_over_contract: None,
            due_on: None,
        }
    }

    fn split_locked(result: Result<Sale, UseCaseError>) -> Detailed {
        match result {
            Err(UseCaseError::Detailed(detailed)) => {
                assert_eq!(detailed.code, "sale_split_locked");
                *detailed
            }
            other => panic!("expected sale_split_locked, got {other:?}"),
        }
    }

    async fn split_with_not_charged_share(kit: &Kit) -> (Sale, Contract, Title) {
        let contract = fixed(kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(kit, &sale, &[(&contract, sacks(40))]).await.unwrap();
        let receivable = kit.store.live_titles().remove(0);
        not_charge(kit, &receivable, 1_000).await;
        (split, contract, receivable)
    }

    #[tokio::test]
    async fn a_price_patch_over_a_share_with_a_live_not_charged_answers_the_not_charged_text_and_keeps_the_keys()
     {
        let kit = Kit::new();
        let (split, contract, receivable) = split_with_not_charged_share(&kit).await;
        let commits = kit.store.commits();

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..patch_of(&split)
            },
        )
        .await;

        let locked = split_locked(result);
        assert_eq!(locked.message, "Estorne o Não cobrado antes.");
        assert_eq!(locked.field.as_deref(), Some("price_per_sack"));
        assert_eq!(locked.title_id, Some(receivable.id()));
        assert_eq!(locked.contract_id, Some(contract.id()));
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn a_contract_patch_over_a_share_with_a_live_not_charged_answers_the_not_charged_text_and_keeps_the_keys()
     {
        let kit = Kit::new();
        let (split, contract, receivable) = split_with_not_charged_share(&kit).await;
        let other = fixed(&kit);
        let commits = kit.store.commits();

        let result = patch(
            &kit,
            UpdateSaleRequest {
                contract_id: Some(other.id()),
                ..patch_of(&split)
            },
        )
        .await;

        let locked = split_locked(result);
        assert_eq!(locked.message, NOT_CHARGED_LIVE);
        assert_eq!(locked.field.as_deref(), Some("contract_id"));
        assert_eq!(locked.title_id, Some(receivable.id()));
        assert_eq!(locked.contract_id, Some(contract.id()));
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn a_patch_over_a_share_settled_with_money_keeps_the_locked_text_of_the_part() {
        let kit = Kit::new();
        let contract = fixed(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(&kit, &sale, &[(&contract, sacks(40))]).await.unwrap();
        kit.pay(&kit.store.live_titles().remove(0), 1_000);

        let result = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..patch_of(&split)
            },
        )
        .await;

        let locked = split_locked(result);
        assert!(
            locked
                .message
                .starts_with("Não é possível mudar o preço: a parte do contrato")
        );
        assert!(
            locked
                .message
                .ends_with("Estorne as baixas ou cancele a nota antes.")
        );
    }

    #[tokio::test]
    async fn a_reversed_not_charged_on_a_share_leaves_the_patch_free() {
        use crate::application::usecases::not_charged::reverse::{
            ReverseOffsetRequest, ReverseOffsetUseCase,
        };

        let kit = Kit::new();
        let (split, _, receivable) = split_with_not_charged_share(&kit).await;
        let offset_id = kit.store.state().offsets[0].id();
        let version = stored_title(&kit, receivable.id()).version();
        ReverseOffsetUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                ReverseOffsetRequest {
                    id: offset_id,
                    reason: "Lançado por engano.".to_string(),
                    version,
                },
            )
            .await
            .unwrap();

        let moved = patch(
            &kit,
            UpdateSaleRequest {
                price_per_sack: Some(6_500),
                ..patch_of(&split)
            },
        )
        .await
        .unwrap();

        assert_eq!(moved.price_per_sack(), Some(6_500));
    }

    #[tokio::test]
    async fn a_detailed_title_has_settlements_gets_the_not_charged_text_and_keeps_its_keys() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        not_charge(&kit, &title, 400).await;
        let contract_id = Uuid::now_v7();

        let refusal = settled_refusal(
            &kit.repositories,
            kit.company_id,
            &[title.id()],
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "title_has_settlements",
                "A conta já tem baixas. Estorne as baixas antes.",
            )
            .with_field("quantity")
            .with_title(title.id())
            .with_contract(contract_id),
        )
        .await;

        match refusal {
            UseCaseError::Detailed(detailed) => {
                assert_eq!(detailed.code, "title_has_settlements");
                assert_eq!(detailed.message, NOT_CHARGED_LIVE);
                assert_eq!(detailed.field.as_deref(), Some("quantity"));
                assert_eq!(detailed.title_id, Some(title.id()));
                assert_eq!(detailed.contract_id, Some(contract_id));
            }
            other => panic!("expected a detailed refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn a_detailed_refusal_of_another_code_keeps_its_text_with_a_live_not_charged() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        not_charge(&kit, &title, 400).await;

        let refusal = settled_refusal(
            &kit.repositories,
            kit.company_id,
            &[title.id()],
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "sale_split_locked",
                "Outro texto.",
            ),
        )
        .await;

        assert!(matches!(
            refusal,
            UseCaseError::Detailed(detailed)
                if detailed.code == "sale_split_locked" && detailed.message == "Outro texto."
        ));
    }

    #[tokio::test]
    async fn a_detailed_title_has_settlements_settled_with_money_keeps_its_text() {
        let kit = Kit::new();
        let title = kit.manual_title(TitleKind::Receivable, "2026-04-10", 1_000);
        kit.pay(&title, 400);

        let refusal = settled_refusal(
            &kit.repositories,
            kit.company_id,
            &[title.id()],
            Detailed::new(
                DetailedStatus::UnprocessableEntity,
                "title_has_settlements",
                "Texto da parte.",
            ),
        )
        .await;

        assert!(matches!(
            refusal,
            UseCaseError::Detailed(detailed) if detailed.message == "Texto da parte."
        ));
    }

    #[tokio::test]
    async fn dropping_a_share_whose_receivable_has_a_live_not_charged_answers_the_not_charged_text()
    {
        let kit = Kit::new();
        let first = fixed(&kit);
        let second = fixed(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(&kit, &sale, &[(&first, sacks(40)), (&second, sacks(40))])
            .await
            .unwrap();
        let first_origin =
            TitleOrigin::SaleAllocation(split.allocation_of(first.id()).unwrap().id());
        not_charge(&kit, &title_of(&kit, first_origin), 1_000).await;
        let commits = kit.store.commits();
        let current = kit
            .repositories
            .sales
            .find(kit.company_id, sale.id())
            .await
            .unwrap()
            .unwrap();

        let result = set(&kit, &current, &[(&second, sacks(40))]).await;

        assert_refused_for_not_charged(result);
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn canceling_a_sale_whose_allocation_receivable_has_a_live_not_charged_is_refused() {
        use crate::application::usecases::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};

        let kit = Kit::new();
        let (split, _, _) = split_with_not_charged_share(&kit).await;
        let commits = kit.store.commits();

        let result = CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: split.id() })
            .await
            .map(|_| ());

        assert_refused_for_not_charged(result);
        assert_eq!(kit.store.commits(), commits);
        assert_ne!(
            kit.store.state().sales[0].status(),
            crate::enterprise::value_objects::commercial_status::CommercialStatus::Canceled
        );
    }

    #[tokio::test]
    async fn dropping_a_share_settled_with_money_keeps_the_settlements_text() {
        let kit = Kit::new();
        let first = fixed(&kit);
        let second = fixed(&kit);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(&kit, &sale, &[(&first, sacks(40)), (&second, sacks(40))])
            .await
            .unwrap();
        let first_origin =
            TitleOrigin::SaleAllocation(split.allocation_of(first.id()).unwrap().id());
        kit.pay(&title_of(&kit, first_origin), 1_000);
        let current = kit
            .repositories
            .sales
            .find(kit.company_id, sale.id())
            .await
            .unwrap()
            .unwrap();

        let result = set(&kit, &current, &[(&second, sacks(40))]).await;

        let (code, message) = match result {
            Err(UseCaseError::Domain(DomainError::Rule { code, message })) => (code, message),
            Err(UseCaseError::Detailed(detailed)) => (detailed.code, detailed.message),
            other => panic!("expected title_has_settlements, got {other:?}"),
        };
        assert_eq!(code, "title_has_settlements");
        assert_ne!(message, NOT_CHARGED_LIVE);
    }

    #[tokio::test]
    async fn shrinking_a_share_fed_by_a_fixation_with_a_live_not_charged_answers_the_not_charged_text()
     {
        let kit = Kit::new();
        let contract = kit.contract(
            ContractKind::Sale,
            1_000,
            Pricing::ToBeFixed,
            PaymentModality::OnFixation,
            Some(0),
            None,
        );
        let fixation = kit.fixation(&contract, 30, 13_000, "2026-03-05");
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(&kit, &sale, &[(&contract, sacks(40))]).await.unwrap();
        let title = title_of(&kit, TitleOrigin::Fixation(fixation.id()));
        not_charge(&kit, &title, title.amount() - 1_000).await;
        let commits = kit.store.commits();

        let result = set(&kit, &split, &[(&contract, sacks(5))]).await;

        assert_refused_for_not_charged(result);
        assert_eq!(kit.store.commits(), commits);
    }

    #[tokio::test]
    async fn ending_the_share_of_a_commission_whose_payable_was_forgiven_answers_the_not_charged_text()
     {
        let kit = Kit::new();
        let plain = fixed(&kit);
        let brokered = fixed(&kit);
        let brokerage = kit.brokerage(&brokered, CommissionRate::PerSack(10), Some("2026-06-30"));
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let split = set(&kit, &sale, &[(&plain, sacks(40)), (&brokered, sacks(40))])
            .await
            .unwrap();
        let payable = kit.broker_payable(brokerage.id()).unwrap();
        not_charge(&kit, &payable, payable.amount() / 2).await;
        let commits = kit.store.commits();
        let current = kit
            .repositories
            .sales
            .find(kit.company_id, split.id())
            .await
            .unwrap()
            .unwrap();

        let result = set(&kit, &current, &[(&plain, sacks(40))]).await;

        assert_refused_for_not_charged(result);
        assert_eq!(kit.store.commits(), commits);
        assert!(
            kit.commissions()
                .iter()
                .all(|commission| commission.status() != CommissionStatus::Reverted)
        );
    }
}
