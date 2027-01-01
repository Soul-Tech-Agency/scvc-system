use chrono::{NaiveDate, Utc};
use shared_kernel::events::MovementRegistered;
use shared_kernel::value_objects::MovementKind;
use shared_kernel::{Actor, DomainError, UseCaseError};
use uuid::Uuid;

use super::NotChargedInput;
use super::preview::{NotChargedPreview, PreviewNotChargedUseCase};
use super::register::{RegisterNotChargedRequest, RegisterNotChargedUseCase};
use super::reverse::{ReverseOffsetRequest, ReverseOffsetUseCase};
use super::token::PreviewKey;
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::application::usecases::brokerage::{
    BrokerageInput, BrokeragePatch, Leftover, RateInput, RateValueInput, change_brokerage, undo,
    write_books,
};
use crate::application::usecases::commission::list::{
    ListCommissionsRequest, ListCommissionsUseCase,
};
use crate::application::usecases::fixtures::{Kit, date, inbox, sacks};
use crate::application::usecases::movement::apply::{ApplyMovementRequest, ApplyMovementUseCase};
use crate::application::usecases::reversal::asked_by;
use crate::application::usecases::sale::reallocation::LineRequest;
use crate::application::usecases::sale::set_allocations::{
    SetSaleAllocationsRequest, SetSaleAllocationsUseCase,
};
use crate::application::usecases::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::usecases::settlement::register::{
    RegisterSettlementRequest, RegisterSettlementUseCase,
};
use crate::enterprise::entities::brokerage::Brokerage;
use crate::enterprise::entities::commission::{Commission, CommissionRecord};
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::broker_debit::BrokerDebitEventKind;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commercial_status::CommercialStatus;
use crate::enterprise::value_objects::commission_origin::CommissionOrigin;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::commission_status::CommissionStatus;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Combinado com o dono: esta venda não será cobrada.";

struct Sold {
    kit: Kit,
    owner: Actor,
    brokerage: Brokerage,
    sale: Sale,
}

fn key() -> PreviewKey {
    PreviewKey::new(&[42u8; 32]).unwrap()
}

fn fixed_price(kit: &Kit) -> Contract {
    kit.contract(
        ContractKind::Sale,
        2_000,
        Pricing::Fixed(12_000),
        PaymentModality::OnDelivery,
        None,
        None,
    )
}

/// 500 sacks sold on a contract with a broker at 10 cents a sack: a commission of 5,000.
async fn sold() -> Sold {
    let kit = Kit::new();
    let owner = kit.owner();
    let contract = fixed_price(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
    let sale = UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract.id()),
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
                due_on: None,
            },
        )
        .await
        .unwrap()
        .data;
    Sold {
        kit,
        owner,
        brokerage,
        sale,
    }
}

fn input(title: &Title, amount: i64, reverse_commission: bool) -> NotChargedInput {
    NotChargedInput {
        title_id: title.id(),
        amount,
        settled_on: today(),
        reason: REASON.to_string(),
        version: title.version(),
        reverse_commission,
    }
}

async fn preview(
    kit: &Kit,
    owner: &Actor,
    input: NotChargedInput,
) -> Result<NotChargedPreview, UseCaseError> {
    PreviewNotChargedUseCase::new(kit.repositories.clone(), kit.ports.clone(), key())
        .handle(owner, input)
        .await
        .map(|response| response.data)
}

impl Sold {
    fn bill(&self) -> Title {
        self.kit
            .store
            .live_titles()
            .into_iter()
            .filter(|title| {
                title.kind() == TitleKind::Receivable
                    && !matches!(title.origin(), TitleOrigin::BrokerDebit(_))
            })
            .max_by_key(Title::open_amount)
            .unwrap()
    }

    fn payable(&self) -> Option<Title> {
        self.kit.broker_payable(self.brokerage.id())
    }

    async fn preview(&self, amount: i64, reverse_commission: bool) -> NotChargedPreview {
        preview(
            &self.kit,
            &self.owner,
            input(&self.bill(), amount, reverse_commission),
        )
        .await
        .unwrap()
    }

    async fn register(
        &self,
        amount: i64,
        reverse_commission: bool,
        preview_token: String,
    ) -> Result<(), UseCaseError> {
        RegisterNotChargedUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone(), key())
            .handle(
                &self.owner,
                RegisterNotChargedRequest {
                    input: input(&self.bill(), amount, reverse_commission),
                    preview_token,
                    retry: None,
                },
            )
            .await
            .map(|_| ())
    }

    async fn not_charge(&self, amount: i64, reverse_commission: bool) {
        let previewed = self.preview(amount, reverse_commission).await;
        self.register(amount, reverse_commission, previewed.preview_token.unwrap())
            .await
            .unwrap();
    }

    async fn undo(&self) {
        let offset_id = self.kit.store.state().offsets[0].id();
        ReverseOffsetUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.owner,
                ReverseOffsetRequest {
                    id: offset_id,
                    reason: "Lançado na conta errada.".to_string(),
                    version: self.bill().version(),
                },
            )
            .await
            .unwrap();
    }

    async fn change_rate(&self, kind: &str, cents: i64) {
        self.change(
            BrokerageInput {
                rate: rate(kind, cents),
                ..BrokerageInput::default()
            },
            None,
        )
        .await;
    }

    async fn change(&self, input: BrokerageInput, leftover: Option<Leftover>) {
        let contract = self.kit.store.state().contracts[0].clone();
        let books = change_brokerage(
            &self.kit.repositories,
            &self.kit.ports,
            &self.owner,
            &contract,
            &BrokeragePatch::Set(input),
            leftover,
        )
        .await
        .unwrap();
        let mut changes = Changes::audited(self.kit.store.actions()[0].clone());
        write_books(&books, &mut changes);
        self.kit
            .repositories
            .unit_of_work
            .commit(changes)
            .await
            .unwrap();
    }
}

fn rate(kind: &str, cents: i64) -> Option<RateInput> {
    Some(RateInput {
        kind: kind.to_string(),
        value: Some(RateValueInput::Cents(cents)),
    })
}

#[tokio::test]
async fn no_leaves_the_commission_as_it_is() {
    let sold = sold().await;

    let previewed = sold.preview(6_000_000, false).await;

    let [(commission, _)] = previewed.commission.commissions.as_slice() else {
        panic!("one commission");
    };
    assert_eq!((commission.value, commission.paid), (Some(5_000), 0));
    assert_eq!(commission.broker_id, sold.kit.broker);
    assert_eq!(previewed.commission.payable, None);
    assert_eq!(previewed.commission.broker_debit_proposed, None);
    sold.not_charge(6_000_000, false).await;
    assert_eq!(sold.bill().open_amount(), 0);
    assert_eq!(sold.kit.commissions()[0].status(), CommissionStatus::Earned);
    assert_eq!(sold.payable().unwrap().amount(), 5_000);
    assert!(sold.kit.store.state().commission_reversals.is_empty());
}

#[tokio::test]
async fn yes_takes_the_whole_unpaid_commission_back_even_on_a_part_of_the_bill() {
    let sold = sold().await;

    let previewed = sold.preview(1_000, true).await;

    let payable = previewed.commission.payable.unwrap();
    assert_eq!(
        (payable.amount_before, payable.amount_after, payable.settled),
        (5_000, 0, 0)
    );
    assert_eq!(previewed.commission.broker_debit_proposed, None);
    assert!(sold.kit.store.state().commission_reversals.is_empty());
    sold.not_charge(1_000, true).await;
    assert_eq!(
        sold.kit.commissions()[0].status(),
        CommissionStatus::Reversed
    );
    assert!(sold.payable().is_none());
    let state = sold.kit.store.state();
    let [reversal] = state.commission_reversals.as_slice() else {
        panic!("one reversal");
    };
    assert_eq!(reversal.amount(), 5_000);
    assert_eq!(reversal.reason_code(), ReversalReason::NotCharged);
    assert_eq!(reversal.reason(), "Não cobrado");
    assert_eq!(reversal.offset_id(), Some(state.offsets[0].id()));
    assert_eq!(reversal.created_by(), sold.owner.user_id());
    assert!(state.broker_debit_proposals.is_empty());
}

#[tokio::test]
async fn a_broker_s_bill_due_in_a_closed_month_keeps_its_commission() {
    let sold = sold().await;
    sold.kit
        .store
        .close_month(sold.kit.company_id, date("2026-06-01"));

    let refused = preview(&sold.kit, &sold.owner, input(&sold.bill(), 6_000_000, true)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-06-01")
    ));
    sold.not_charge(6_000_000, false).await;
    assert_eq!(sold.kit.commissions()[0].status(), CommissionStatus::Earned);
    assert_eq!(sold.payable().unwrap().amount(), 5_000);
}

#[tokio::test]
async fn yes_on_a_paid_commission_keeps_what_was_paid_and_only_proposes_the_debit() {
    let sold = sold().await;
    sold.kit.pay(&sold.payable().unwrap(), 3_000);

    let previewed = sold.preview(6_000_000, true).await;

    assert_eq!(previewed.commission.commissions[0].0.paid, 3_000);
    let payable = previewed.commission.payable.unwrap();
    assert_eq!(
        (payable.amount_before, payable.amount_after, payable.settled),
        (5_000, 3_000, 3_000)
    );
    assert_eq!(previewed.commission.broker_debit_proposed, Some(3_000));
    sold.not_charge(6_000_000, true).await;
    let payable = sold.payable().unwrap();
    assert_eq!((payable.amount(), payable.open_amount()), (3_000, 0));
    let state = sold.kit.store.state();
    let proposed: Vec<i64> = state
        .broker_debit_proposals
        .iter()
        .map(|proposal| proposal.amount())
        .collect();
    assert_eq!(proposed, [3_000]);
    assert!(state.transactions.is_empty());
}

impl Sold {
    async fn preview_charging_the_broker(&self) -> NotChargedPreview {
        let (repositories, ports) = (&self.kit.repositories, &self.kit.ports);
        PreviewNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
            .confirming_debits()
            .handle(&self.owner, input(&self.bill(), 6_000_000, true))
            .await
            .unwrap()
            .data
    }

    async fn register_charging_the_broker(
        &self,
        previewed: &NotChargedPreview,
    ) -> Result<(), UseCaseError> {
        let (repositories, ports) = (&self.kit.repositories, &self.kit.ports);
        RegisterNotChargedUseCase::new(repositories.clone(), ports.clone(), key())
            .confirming_debits()
            .handle(
                &self.owner,
                RegisterNotChargedRequest {
                    input: input(&self.bill(), 6_000_000, true),
                    preview_token: previewed.preview_token.clone().unwrap(),
                    retry: None,
                },
            )
            .await
            .map(|_| ())
    }

    /// "Não cobrar" of the whole bill with the commission, with the debits on. Answers whether the
    /// preview said that it confirms the broker's debit.
    async fn waive_charging_the_broker(&self) -> bool {
        let previewed = self.preview_charging_the_broker().await;
        self.register_charging_the_broker(&previewed).await.unwrap();
        previewed.commission.broker_debit_confirms
    }

    fn debit_bill(&self) -> Option<Title> {
        let state = self.kit.store.state();
        let origin = TitleOrigin::BrokerDebit(state.broker_debit_proposals.first()?.id());
        let mut titles = state.titles.iter();
        titles.find(|title| title.origin() == origin).cloned()
    }
}

#[tokio::test]
async fn the_waiver_creates_the_bill_in_the_same_commit() {
    let sold = sold().await;
    sold.kit.pay(&sold.payable().unwrap(), 3_000);
    let commits = sold.kit.store.commits();

    assert!(sold.waive_charging_the_broker().await);

    assert_eq!(sold.kit.store.commits(), commits + 1);
    let bill = sold.debit_bill().unwrap();
    assert_eq!(
        (bill.kind(), bill.partner_id(), bill.open_amount()),
        (TitleKind::Receivable, Some(sold.kit.broker), 3_000)
    );
    assert_eq!(bill.installments()[0].due_on(), today());
    let event = sold.kit.store.state().broker_debit_events[0].clone();
    assert_eq!(
        (event.seq, event.kind, event.amount, event.title_id),
        (1, BrokerDebitEventKind::Confirmed, 3_000, Some(bill.id()))
    );
    assert_eq!(event.created_by, sold.owner.user_id());
    let actions = sold.kit.store.actions();
    let action = actions
        .iter()
        .find(|action| action.action == "finance.title.not_charged")
        .unwrap();
    let change = &action.after.as_ref().unwrap()["broker_debit_changes"][0];
    assert_eq!(change["title_id"], bill.id().to_string());
}

#[tokio::test]
async fn the_waiver_charges_nothing_from_a_removed_broker_an_unpaid_one_or_while_off() {
    for case in ["removed", "unpaid", "off"] {
        let sold = sold().await;
        if case != "unpaid" {
            sold.kit.pay(&sold.payable().unwrap(), 3_000);
        }
        if case == "removed" {
            sold.kit
                .partners
                .remove(sold.kit.company_id, sold.kit.broker);
        }

        let confirms = if case == "off" {
            let previewed = sold.preview(6_000_000, true).await;
            sold.not_charge(6_000_000, true).await;
            previewed.commission.broker_debit_confirms
        } else {
            sold.waive_charging_the_broker().await
        };

        assert!(!confirms, "{case}");
        assert!(sold.debit_bill().is_none(), "{case}");
        let state = sold.kit.store.state();
        assert!(state.broker_debit_events.is_empty(), "{case}");
        let proposed = usize::from(case != "unpaid");
        assert_eq!(state.broker_debit_proposals.len(), proposed, "{case}");
    }
}

#[tokio::test]
async fn a_broker_removed_after_the_preview_makes_it_stale() {
    let sold = sold().await;
    sold.kit.pay(&sold.payable().unwrap(), 3_000);
    let previewed = sold.preview_charging_the_broker().await;
    sold.kit
        .partners
        .remove(sold.kit.company_id, sold.kit.broker);
    let commits = sold.kit.store.commits();

    let refused = sold.register_charging_the_broker(&previewed).await;

    assert!(
        matches!(
            refused,
            Err(UseCaseError::Conflict {
                code: "preview_stale",
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(sold.kit.store.commits(), commits);
}

#[tokio::test]
async fn undoing_the_waiver_keeps_the_bill() {
    let sold = sold().await;
    sold.kit.pay(&sold.payable().unwrap(), 3_000);
    sold.waive_charging_the_broker().await;

    sold.undo().await;

    let bill = sold.debit_bill().unwrap();
    assert!(!bill.is_removed() && !bill.is_reversed());
    assert_eq!(bill.open_amount(), 3_000);
    assert_eq!(sold.kit.store.state().broker_debit_events.len(), 1);
}

#[tokio::test]
async fn the_audit_carries_the_commission_and_no_typed_text_outside_the_reason() {
    let sold = sold().await;
    sold.not_charge(6_000_000, true).await;

    let action = sold.kit.store.actions().last().unwrap().clone();

    assert_eq!(action.action, "finance.title.not_charged");
    let after = action.after.as_ref().unwrap();
    let book = &after["commissions"][0];
    assert_eq!(book["reversals"][0]["reason_code"], "not_charged");
    assert_eq!(book["payable"]["amount_before"], 5_000);
    assert!(!after["commissions"].to_string().contains(REASON));
    assert!(action.subject_ids.contains(&sold.kit.broker));
}

#[tokio::test]
async fn undoing_the_not_charged_never_gives_the_commission_back() {
    let sold = sold().await;
    sold.not_charge(6_000_000, true).await;

    sold.undo().await;

    assert_eq!(sold.bill().open_amount(), 6_000_000);
    assert_eq!(
        sold.kit.commissions()[0].status(),
        CommissionStatus::Reversed
    );
    assert!(sold.payable().is_none());
}

#[tokio::test]
async fn a_sale_undone_later_skips_the_commission_already_taken_back() {
    let sold = sold().await;
    sold.not_charge(6_000_000, true).await;
    sold.undo().await;

    ApplyMovementUseCase::new(sold.kit.repositories.clone(), sold.kit.ports.clone())
        .handle(
            &sold.kit.system(),
            ApplyMovementRequest {
                movement: MovementRegistered {
                    movement_id: Uuid::now_v7(),
                    company_id: sold.kit.company_id,
                    product_id: sold.kit.soybean.id,
                    category: "grain".to_string(),
                    kind: MovementKind::Reversal,
                    transfer_purpose: None,
                    counterparty_id: None,
                    source_ticket_id: None,
                    input_purchase_id: None,
                    purchase_id: None,
                    reverses_id: Some(sold.sale.movement_id()),
                    occurred_at: Utc::now(),
                    changes: Vec::new(),
                    origin: None,
                    grain_debt_action_id: None,
                    price_per_sack: None,
                    due_on: None,
                    residue_of_ticket_id: None,
                    reverses_transfer_purpose: None,
                    actor_user_id: None,
                    covered_quantity: None,
                },
                inbox: inbox("finance.MovementRegistered"),
            },
        )
        .await
        .unwrap();

    let state = sold.kit.store.state();
    assert_eq!(state.sales[0].status(), CommercialStatus::Canceled);
    assert_eq!(state.commission_reversals.len(), 1);
    assert!(state.broker_debit_proposals.is_empty());
}

#[tokio::test]
async fn a_new_commission_rule_never_earns_again_on_a_sale_whose_commission_was_taken_back() {
    let sold = sold().await;
    sold.not_charge(6_000_000, true).await;

    sold.change_rate("fixed", 9_000).await;
    sold.change_rate("per_sack", 20).await;

    let earned: Vec<Commission> = sold
        .kit
        .commissions()
        .into_iter()
        .filter(|commission| commission.status().is_active())
        .collect();
    assert!(earned.is_empty(), "{earned:?}");
}

/// The commission of a load sold before its parts existed: under the load, not under its part.
fn put_the_commission_under_the_load(sold: &Sold) {
    sold.kit.store.seed(|state| {
        let stored = state.commissions[0].clone();
        state.commissions[0] = Commission::restore(CommissionRecord {
            id: stored.id(),
            company_id: stored.company_id(),
            brokerage_id: stored.brokerage_id(),
            origin: CommissionOrigin::Sale(sold.sale.id()),
            earned_on: today(),
            rate: CommissionRate::PerSack(10),
            value: Some(5_000),
            status: CommissionStatus::Earned,
            created_at: Utc::now(),
        })
        .unwrap();
    });
}

fn active_values(kit: &Kit) -> Vec<Option<i64>> {
    kit.commissions()
        .into_iter()
        .filter(|commission| commission.status().is_active())
        .map(|commission| commission.value())
        .collect()
}

#[tokio::test]
async fn an_old_commission_under_the_load_taken_back_by_not_charging_never_comes_back() {
    let sold = sold().await;
    put_the_commission_under_the_load(&sold);
    sold.not_charge(6_000_000, true).await;

    sold.change_rate("fixed", 9_000).await;
    sold.change_rate("per_sack", 20).await;

    assert!(active_values(&sold.kit).is_empty());
}

#[tokio::test]
async fn a_commission_under_the_load_reversed_for_another_reason_is_still_owed_to_its_part() {
    let sold = sold().await;
    put_the_commission_under_the_load(&sold);
    let books = undo(
        &sold.kit.repositories,
        sold.kit.company_id,
        &[CommissionOrigin::Sale(sold.sale.id())],
        Some(asked_by(&sold.owner, ReversalReason::AllocationEnded)),
    )
    .await
    .unwrap();
    let mut changes = Changes::audited(sold.kit.store.actions()[0].clone());
    write_books(&books, &mut changes);
    sold.kit
        .repositories
        .unit_of_work
        .commit(changes)
        .await
        .unwrap();
    assert!(active_values(&sold.kit).is_empty());

    sold.change_rate("fixed", 9_000).await;
    sold.change_rate("per_sack", 20).await;

    assert_eq!(active_values(&sold.kit), [Some(10_000)]);
}

#[tokio::test]
async fn a_changed_answer_or_broker_bill_makes_the_preview_stale() {
    let sold = sold().await;
    let token = sold.preview(6_000_000, false).await.preview_token.unwrap();

    let changed = sold.register(6_000_000, true, token.clone()).await;
    let paid = sold.kit.pay(&sold.payable().unwrap(), 3_000);
    sold.kit.store_title(&paid.next_version());
    let after_a_payment = sold.register(6_000_000, false, token).await;

    for refused in [changed, after_a_payment] {
        assert!(
            matches!(
                refused,
                Err(UseCaseError::Conflict {
                    code: "preview_stale",
                    ..
                })
            ),
            "{refused:?}"
        );
    }
    assert!(sold.kit.store.state().offsets.is_empty());
}

#[tokio::test]
async fn rejects_yes_on_a_bill_without_a_commission() {
    let kit = Kit::new();
    let title = title_of(&kit, TitleOrigin::Manual);

    let refused = preview(&kit, &kit.owner(), input(&title, 9_000, true)).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::Domain(DomainError::Invalid {
            field: "reverse_commission",
            ..
        }))
    ));
}

#[tokio::test]
async fn a_part_takes_back_only_its_own_commission() {
    let kit = Kit::new();
    let owner = kit.owner();
    let (first, second) = (fixed_price(&kit), fixed_price(&kit));
    for contract in [&first, &second] {
        kit.brokerage(contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    }
    let sale = kit.sale(kit.buyer, 500, "2026-03-10T15:00:00Z");
    let line = |contract: &Contract, count: i64| LineRequest {
        contract_id: contract.id(),
        quantity: sacks(count),
    };
    let sale = SetSaleAllocationsUseCase::new(
        kit.repositories.clone(),
        kit.ports.clone(),
        kit.fiscal_notes.clone(),
    )
    .handle(
        &owner,
        SetSaleAllocationsRequest {
            id: sale.id(),
            version: sale.version(),
            allocations: vec![line(&first, 200), line(&second, 300)],
            remainder_price_per_sack: None,
            confirm_over_contract: false,
            confirm_end_allocations: false,
            correction: None,
        },
    )
    .await
    .unwrap()
    .data;
    let part = sale.allocation_of(first.id()).unwrap().id();
    let title = kit
        .store
        .live_titles()
        .into_iter()
        .find(|title| title.origin() == TitleOrigin::SaleAllocation(part))
        .unwrap();

    let previewed = preview(&kit, &owner, input(&title, title.open_amount(), true))
        .await
        .unwrap();

    let values: Vec<Option<i64>> = previewed
        .commission
        .commissions
        .iter()
        .map(|(commission, _)| commission.value)
        .collect();
    assert_eq!(values, [Some(2_000)]);
}

fn title_of(kit: &Kit, origin: TitleOrigin) -> Title {
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.buyer),
        description: "Venda de Soja",
        category_id: kit.income().id(),
        origin,
        installments: vec![InstallmentDraft {
            due_on: today(),
            amount: 9_000,
        }],
    })
    .unwrap();
    kit.store_title(&title);
    title
}

#[tokio::test]
async fn the_bill_and_the_commission_of_a_whole_load_may_be_under_different_origins() {
    for bill_under_the_sale in [true, false] {
        let kit = Kit::new();
        let contract = fixed_price(&kit);
        let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), None);
        let mut sale = kit.sale(kit.buyer, 100, "2026-03-10T15:00:00Z");
        sale.price_by_fixed_contract(contract.id(), 6_500, None)
            .unwrap();
        kit.store_sale(&sale);
        let allocation_id = sale.whole_allocation_id().unwrap();
        let (bill, earned) = if bill_under_the_sale {
            (
                TitleOrigin::Sale(sale.id()),
                CommissionOrigin::SaleAllocation(allocation_id),
            )
        } else {
            (
                TitleOrigin::SaleAllocation(allocation_id),
                CommissionOrigin::Sale(sale.id()),
            )
        };
        let commission = Commission::restore(CommissionRecord {
            id: Uuid::now_v7(),
            company_id: kit.company_id,
            brokerage_id: brokerage.id(),
            origin: earned,
            earned_on: today(),
            rate: CommissionRate::PerSack(10),
            value: Some(1_000),
            status: CommissionStatus::Earned,
            created_at: Utc::now(),
        })
        .unwrap();
        kit.store.seed(|state| state.commissions.push(commission));
        let title = title_of(&kit, bill);

        let previewed = preview(&kit, &kit.owner(), input(&title, 9_000, true))
            .await
            .unwrap();

        assert_eq!(previewed.commission.commissions.len(), 1);
    }
}

/// The broker of `sold` moves to a fixed amount of 50,000, receives 20,000 of it and is replaced,
/// keeping the whole amount, on 2026-04-01. Answers the new brokerage.
async fn replaced_after_part_of_a_fixed_amount(sold: &Sold, kind: &str, cents: i64) -> Uuid {
    sold.change_rate("fixed", 50_000).await;
    sold.kit.pay(&sold.payable().unwrap(), 20_000);
    let other = Uuid::now_v7();
    sold.kit
        .partners
        .set(sold.kit.company_id, other, "Outro Corretor");
    sold.change(
        BrokerageInput {
            broker_id: Some(other),
            rate: rate(kind, cents),
            ..BrokerageInput::default()
        },
        Some(Leftover {
            keeps: 50_000,
            passes: None,
        }),
    )
    .await;
    sold.kit
        .end_brokerage(sold.brokerage.id(), "2026-04-01T15:00:00Z");
    sold.kit
        .brokerages()
        .into_iter()
        .find(|brokerage| brokerage.broker_id() == other)
        .unwrap()
        .id()
}

async fn deliver(sold: &Sold, occurred_at: &str) {
    let contract_id = sold.kit.store.state().contracts[0].id();
    let sale = sold.kit.sale(sold.kit.buyer, 500, occurred_at);
    UpdateSaleUseCase::new(sold.kit.repositories.clone(), sold.kit.ports.clone())
        .handle(
            &sold.owner,
            UpdateSaleRequest {
                id: sale.id(),
                buyer_id: None,
                price_per_sack: None,
                contract_id: Some(contract_id),
                version: None,
                confirm_end_allocations: None,
                confirm_over_contract: None,
                due_on: None,
            },
        )
        .await
        .unwrap();
}

fn active_of(kit: &Kit, brokerage_id: Uuid) -> Vec<(NaiveDate, Option<i64>)> {
    kit.commissions()
        .into_iter()
        .filter(|commission| {
            commission.brokerage_id() == brokerage_id && commission.status().is_active()
        })
        .map(|commission| (commission.earned_on(), commission.value()))
        .collect()
}

fn values_of(kit: &Kit, brokerage_id: Uuid) -> Vec<Option<i64>> {
    active_of(kit, brokerage_id)
        .into_iter()
        .map(|(_, value)| value)
        .collect()
}

#[tokio::test]
async fn a_new_rate_of_the_new_broker_pays_only_the_load_the_old_fixed_amount_did_not_cover() {
    let sold = sold().await;
    let next = replaced_after_part_of_a_fixed_amount(&sold, "fixed", 40_000).await;
    deliver(&sold, "2026-05-10T15:00:00Z").await;

    sold.change_rate("per_sack", 10).await;

    assert_eq!(
        active_of(&sold.kit, next),
        [(date("2026-05-10"), Some(5_000))]
    );
    assert_eq!(values_of(&sold.kit, sold.brokerage.id()), [Some(50_000)]);
}

#[tokio::test]
async fn a_commission_not_charged_before_or_after_the_replacement_returns_to_neither_broker() {
    let sold = sold().await;
    sold.not_charge(6_000_000, true).await;
    let next = replaced_after_part_of_a_fixed_amount(&sold, "fixed", 40_000).await;
    sold.change_rate("per_sack", 10).await;
    deliver(&sold, "2026-05-10T15:00:00Z").await;
    assert_eq!(
        active_of(&sold.kit, next),
        [(date("2026-05-10"), Some(5_000))]
    );
    sold.not_charge(6_000_000, true).await;

    sold.change_rate("fixed", 30_000).await;
    sold.change_rate("per_sack", 20).await;

    assert!(active_of(&sold.kit, next).is_empty());
    assert_eq!(values_of(&sold.kit, sold.brokerage.id()), [Some(50_000)]);
    assert_eq!(sold.kit.store.state().commission_reversals.len(), 2);
}

#[tokio::test]
async fn a_load_of_before_the_replacement_is_already_paid_by_the_old_fixed_amount() {
    let sold = sold().await;
    let next = replaced_after_part_of_a_fixed_amount(&sold, "per_sack", 10).await;

    deliver(&sold, "2026-03-31T15:00:00Z").await;
    deliver(&sold, "2026-04-01T15:00:00Z").await;

    assert_eq!(
        active_of(&sold.kit, next),
        [(date("2026-04-01"), Some(5_000))]
    );
    assert_eq!(values_of(&sold.kit, sold.brokerage.id()), [Some(50_000)]);
}

/// The broker receives the 5,000 of a load whose buyer won't pay, and that commission is reversed.
async fn paid_and_reversed() -> Sold {
    let sold = sold().await;
    sold.kit.pay(&sold.payable().unwrap(), 5_000);
    sold.not_charge(6_000_000, true).await;
    sold
}

async fn open_of(kit: &Kit, brokerage_id: Uuid) -> Vec<Option<i64>> {
    ListCommissionsUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            ListCommissionsRequest {
                page: None,
                per_page: None,
                broker_id: None,
                contract_id: None,
                brokerage_id: Some(brokerage_id),
                status: None,
                from: None,
                to: None,
            },
        )
        .await
        .unwrap()
        .data
        .iter()
        .filter(|view| view.commission.status().counts())
        .map(|view| view.open)
        .collect()
}

#[tokio::test]
async fn what_was_paid_for_a_reversed_commission_pays_no_later_one() {
    let sold = paid_and_reversed().await;

    deliver(&sold, "2026-03-11T15:00:00Z").await;

    assert_eq!(sold.payable().unwrap().open_amount(), 5_000);
    assert_eq!(open_of(&sold.kit, sold.brokerage.id()).await, [Some(5_000)]);
    let previewed = sold.preview(6_000_000, true).await;
    assert_eq!(previewed.commission.commissions[0].0.paid, 0);
    assert_eq!(previewed.commission.broker_debit_proposed, None);
}

#[tokio::test]
async fn a_payment_marks_the_commission_after_a_reversed_one_and_pays_it_whole() {
    let sold = paid_and_reversed().await;
    deliver(&sold, "2026-03-11T15:00:00Z").await;
    let account = sold.kit.account("Caixa", 0);
    let later = sold
        .kit
        .commissions()
        .into_iter()
        .find(|commission| commission.status() == CommissionStatus::Earned)
        .unwrap();

    RegisterSettlementUseCase::new(sold.kit.repositories.clone(), sold.kit.ports.clone())
        .with_commissions(vec![(later.id(), 5_000)])
        .handle(
            &sold.owner,
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: sold.payable().unwrap().id(),
                version: None,
                installment_number: 1,
                account_id: account.id(),
                amount: 5_000,
                interest: 0,
                discount: 0,
                settled_on: today(),
            },
        )
        .await
        .unwrap();

    assert_eq!(sold.payable().unwrap().open_amount(), 0);
    assert_eq!(open_of(&sold.kit, sold.brokerage.id()).await, [Some(0)]);
}

#[tokio::test]
async fn a_later_load_of_a_closed_month_is_wholly_open_in_its_own_installment() {
    let sold = paid_and_reversed().await;
    sold.kit
        .store
        .close_month(sold.kit.company_id, date("2026-06-01"));

    deliver(&sold, "2026-03-11T15:00:00Z").await;

    assert_eq!(sold.payable().unwrap().installments().len(), 2);
    assert_eq!(open_of(&sold.kit, sold.brokerage.id()).await, [Some(5_000)]);
}

#[tokio::test]
async fn what_the_old_broker_keeps_and_passes_on_leaves_the_reversed_commission_out() {
    let sold = paid_and_reversed().await;
    deliver(&sold, "2026-03-11T15:00:00Z").await;
    let other = Uuid::now_v7();
    sold.kit
        .partners
        .set(sold.kit.company_id, other, "Outro Corretor");

    sold.change(
        BrokerageInput {
            broker_id: Some(other),
            ..BrokerageInput::default()
        },
        Some(Leftover {
            keeps: 7_000,
            passes: Some(3_000),
        }),
    )
    .await;

    let next = sold
        .kit
        .brokerages()
        .into_iter()
        .find(|brokerage| brokerage.broker_id() == other)
        .unwrap();
    assert_eq!(open_of(&sold.kit, sold.brokerage.id()).await, [Some(2_000)]);
    assert_eq!(open_of(&sold.kit, next.id()).await, [Some(3_000)]);
}
