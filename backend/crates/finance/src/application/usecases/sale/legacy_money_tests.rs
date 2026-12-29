use uuid::Uuid;

use super::cancel::{CancelSaleRequest, CancelSaleUseCase};
use super::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::brokerage::{
    BrokerageInput, BrokeragePatch, RateInput, RateValueInput, sale_commission_origins,
};
use crate::application::usecases::commercial::{sale_title_origins, undo_sale};
use crate::application::usecases::contract::update::{
    UpdateContractRequest, UpdateContractUseCase,
};
use crate::application::usecases::fixation::register::{
    RegisterFixationRequest, RegisterFixationUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, sacks};
use crate::application::usecases::reversal::asked_by;
use crate::enterprise::entities::commission::{Commission, CommissionRecord};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{Title, TitleRecord};
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// Where the money of a sale given whole to a contract may be stored: ADR 0037 R2 moves no row, so
/// both are read for good.
#[derive(Debug, Clone, Copy)]
enum Under {
    Sale,
    Allocation,
}

const BOTH: [Under; 2] = [Under::Sale, Under::Allocation];

fn contract(kit: &Kit, pricing: Pricing) -> Contract {
    let modality = if pricing == Pricing::ToBeFixed {
        PaymentModality::OnFixation
    } else {
        PaymentModality::OnDelivery
    };
    kit.contract(ContractKind::Sale, 1_000, pricing, modality, None, None)
}

async fn allocate(kit: &Kit, sale_id: Uuid, contract: &Contract) -> Sale {
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale_id,
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
            },
        )
        .await
        .unwrap()
        .data
}

fn moved_title(title: &Title, origin: TitleOrigin) -> Title {
    Title::restore(TitleRecord {
        id: title.id(),
        company_id: title.company_id(),
        kind: title.kind(),
        partner_id: title.partner_id(),
        description: title.description().to_string(),
        category_id: title.category_id(),
        origin,
        planting_id: title.planting_id(),
        purchase_request_id: title.purchase_request_id(),
        fiscal_invoice_id: title.fiscal_invoice_id(),
        installments: title.installments().to_vec(),
        version: title.version(),
        created_at: title.created_at(),
        deleted_at: title.deleted_at(),
        origin_seq: 1,
        reversed_by_offset_id: None,
    })
    .unwrap()
}

fn moved_commission(commission: &Commission, origin: CommissionOrigin) -> Commission {
    Commission::restore(CommissionRecord {
        id: commission.id(),
        company_id: commission.company_id(),
        brokerage_id: commission.brokerage_id(),
        origin,
        earned_on: commission.earned_on(),
        rate: commission.rate(),
        value: commission.value(),
        status: commission.status(),
        created_at: commission.created_at(),
    })
    .unwrap()
}

fn store_under(kit: &Kit, sale: &Sale, under: Under) {
    let allocation_id = sale.whole_allocation_id().unwrap();
    let (title_origin, commission_origin) = match under {
        Under::Sale => (
            TitleOrigin::Sale(sale.id()),
            CommissionOrigin::Sale(sale.id()),
        ),
        Under::Allocation => (
            TitleOrigin::SaleAllocation(allocation_id),
            CommissionOrigin::SaleAllocation(allocation_id),
        ),
    };
    let titles = sale_title_origins(sale);
    let commissions = sale_commission_origins(sale);
    kit.store.seed(|state| {
        for title in &mut state.titles {
            if titles.contains(&title.origin()) {
                *title = moved_title(title, title_origin);
            }
        }
        for commission in &mut state.commissions {
            if commissions.contains(&commission.origin()) {
                *commission = moved_commission(commission, commission_origin);
            }
        }
    });
}

fn live_commissions(kit: &Kit, sale: &Sale) -> Vec<Commission> {
    let origins = sale_commission_origins(sale);
    kit.commissions()
        .into_iter()
        .filter(|commission| {
            origins.contains(&commission.origin()) && commission.status().is_active()
        })
        .collect()
}

async fn change_brokerage(kit: &Kit, contract: &Contract, patch: BrokeragePatch) {
    UpdateContractUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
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
        .await
        .unwrap();
}

fn rate(kit: &Kit, kind: &str, cents: i64) -> BrokeragePatch {
    BrokeragePatch::Set(BrokerageInput {
        broker_id: Some(kit.broker),
        rate: Some(RateInput {
            kind: kind.to_string(),
            value: Some(RateValueInput::Cents(cents)),
        }),
        due_on: None,
    })
}

#[tokio::test]
async fn undoing_a_sale_reverses_its_receivable_wherever_it_is_stored() {
    for under in BOTH {
        let kit = Kit::new();
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let sale = allocate(&kit, sale.id(), &contract(&kit, Pricing::Fixed(6_500))).await;
        store_under(&kit, &sale, under);
        let mut changes = Changes::default();

        let undone = undo_sale(
            &kit.repositories,
            &kit.owner(),
            sale,
            asked_by(&kit.owner(), ReversalReason::TicketReversed),
            &mut changes,
        )
        .await
        .unwrap();

        assert_eq!(
            undone.sale.status(),
            CommercialStatus::Canceled,
            "{under:?}"
        );
        assert!(
            matches!(changes.titles.as_slice(), [Stored::Changed(title)] if title.is_reversed()),
            "{under:?}"
        );
    }
}

#[tokio::test]
async fn canceling_a_sale_reverses_its_commission_wherever_it_is_stored() {
    for under in BOTH {
        let kit = Kit::new();
        let to_be_fixed = contract(&kit, Pricing::ToBeFixed);
        kit.brokerage(&to_be_fixed, CommissionRate::PerSack(10), None);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let sale = allocate(&kit, sale.id(), &to_be_fixed).await;
        store_under(&kit, &sale, under);
        assert_eq!(live_commissions(&kit, &sale).len(), 1, "{under:?}");

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
            .await
            .unwrap();

        assert!(live_commissions(&kit, &sale).is_empty(), "{under:?}");
    }
}

#[tokio::test]
async fn moving_a_sale_to_another_contract_leaves_one_live_commission() {
    for under in BOTH {
        let kit = Kit::new();
        let first = contract(&kit, Pricing::ToBeFixed);
        let second = contract(&kit, Pricing::Fixed(6_500));
        for brokered in [&first, &second] {
            kit.brokerage(brokered, CommissionRate::PerSack(10), None);
        }
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let before = allocate(&kit, sale.id(), &first).await;
        store_under(&kit, &before, under);

        allocate(&kit, sale.id(), &second).await;

        let commissions = kit.commissions();
        let live = commissions
            .iter()
            .filter(|commission| commission.status().is_active())
            .count();
        assert_eq!((live, commissions.len()), (1, 2), "{under:?}");
    }
}

#[tokio::test]
async fn a_new_rate_revalues_the_commission_wherever_it_is_stored() {
    for under in BOTH {
        let kit = Kit::new();
        let fixed = contract(&kit, Pricing::Fixed(6_500));
        kit.brokerage(&fixed, CommissionRate::PerSack(10), None);
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
        let sale = allocate(&kit, sale.id(), &fixed).await;
        store_under(&kit, &sale, under);

        change_brokerage(&kit, &fixed, rate(&kit, "per_sack", 20)).await;

        let live = live_commissions(&kit, &sale);
        assert_eq!(live.len(), 1, "{under:?}");
        assert_eq!(live[0].value(), Some(10_000), "{under:?}");
    }
}

#[tokio::test]
async fn a_new_brokerage_never_earns_again_what_an_ended_one_earned() {
    for under in BOTH {
        let kit = Kit::new();
        let fixed = contract(&kit, Pricing::Fixed(6_500));
        let ended = kit.brokerage(&fixed, CommissionRate::PerSack(10), Some("2026-06-30"));
        let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
        let sale = allocate(&kit, sale.id(), &fixed).await;
        kit.pay(&kit.broker_payable(ended.id()).unwrap(), 5_000);
        store_under(&kit, &sale, under);
        change_brokerage(&kit, &fixed, BrokeragePatch::Remove).await;
        change_brokerage(&kit, &fixed, rate(&kit, "fixed", 50_000)).await;

        change_brokerage(&kit, &fixed, rate(&kit, "per_sack", 20)).await;

        let live = live_commissions(&kit, &sale);
        assert_eq!(live.len(), 1, "{under:?}");
        assert_eq!(live[0].brokerage_id(), ended.id(), "{under:?}");
    }
}

#[tokio::test]
async fn a_fixation_values_the_percentage_commission_wherever_it_is_stored() {
    for under in BOTH {
        let kit = Kit::new();
        let to_be_fixed = contract(&kit, Pricing::ToBeFixed);
        kit.brokerage(&to_be_fixed, CommissionRate::Percentage(100), None);
        let sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        let sale = allocate(&kit, sale.id(), &to_be_fixed).await;
        store_under(&kit, &sale, under);
        assert!(live_commissions(&kit, &sale)[0].is_pending(), "{under:?}");

        RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
            .handle(
                &kit.owner(),
                RegisterFixationRequest {
                    retry: None,
                    contract_id: to_be_fixed.id(),
                    quantity: sacks(100),
                    price_per_sack: 6_500,
                    fixed_on: date("2026-03-12"),
                },
            )
            .await
            .unwrap();

        let live = live_commissions(&kit, &sale);
        assert_eq!(live.len(), 1, "{under:?}");
        assert_eq!(live[0].status(), CommissionStatus::Earned, "{under:?}");
        assert!(live[0].value().is_some(), "{under:?}");
    }
}
