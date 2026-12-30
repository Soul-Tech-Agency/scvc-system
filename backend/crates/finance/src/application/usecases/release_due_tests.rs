use chrono::NaiveDate;
use uuid::Uuid;

use super::commercial::{fixation_title, undo_sale};
use super::fixation::register::{RegisterFixationRequest, RegisterFixationUseCase};
use super::fixtures::{Kit, date, sacks};
use super::reversal::asked_by;
use super::sale::cancel::{CancelSaleRequest, CancelSaleUseCase};
use super::sale::set_allocations::{SetSaleAllocationsRequest, SetSaleAllocationsUseCase};
use super::sale::update::{UpdateSaleRequest, UpdateSaleUseCase};
use crate::application::repositories::traits::unit_of_work::Changes;
use crate::enterprise::entities::offset::ReversalDraft;
use crate::enterprise::entities::sale::Sale;
use crate::enterprise::entities::title::Title;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::contract_kind::ContractKind;
use crate::enterprise::value_objects::payment_modality::PaymentModality;
use crate::enterprise::value_objects::pricing::Pricing;
use crate::enterprise::value_objects::reversal_reason::ReversalReason;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const FIRST: i64 = 7_800_000;
const SECOND: i64 = 5_200_000;

#[derive(Clone, Copy)]
enum Undo {
    Cancel,
    Ticket,
    Split,
}

struct Loads {
    kit: Kit,
    sales: [Sale; 2],
}

async fn allocate(kit: &Kit, sale_id: Uuid, contract_id: Uuid) {
    UpdateSaleUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            UpdateSaleRequest {
                id: sale_id,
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
        .unwrap();
}

/// One fixation over two loads: the first due on 09/04, the second on 19/04.
async fn two_loads() -> Loads {
    let kit = Kit::new();
    let contract = kit.contract(
        ContractKind::Sale,
        2_000,
        Pricing::ToBeFixed,
        PaymentModality::Term,
        Some(30),
        None,
    );
    let first = kit.sale(kit.buyer, 600, "2026-03-05T15:00:00Z");
    allocate(&kit, first.id(), contract.id()).await;
    RegisterFixationUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterFixationRequest {
                retry: None,
                contract_id: contract.id(),
                quantity: sacks(1_000),
                price_per_sack: 13_000,
                fixed_on: date("2026-03-10"),
            },
        )
        .await
        .unwrap();
    let second = kit.sale(kit.buyer, 400, "2026-03-20T15:00:00Z");
    allocate(&kit, second.id(), contract.id()).await;
    let sales = [first.id(), second.id()].map(|id| {
        let state = kit.store.state();
        state
            .sales
            .iter()
            .find(|sale| sale.id() == id)
            .unwrap()
            .clone()
    });
    Loads { kit, sales }
}

fn receivable(titles: impl IntoIterator<Item = Title>) -> Title {
    titles
        .into_iter()
        .find(|title| matches!(title.origin(), TitleOrigin::Fixation(_)))
        .unwrap()
}

fn open(title: &Title) -> Vec<(NaiveDate, i64)> {
    title
        .installments()
        .iter()
        .map(|installment| (installment.due_on(), installment.open()))
        .collect()
}

async fn undone(how: Undo, load: usize, paid: Option<usize>) -> Vec<(NaiveDate, i64)> {
    let Loads { kit, sales } = two_loads().await;
    if let Some(paid) = paid {
        let mut title = receivable(kit.store.live_titles());
        let (number, amount) = [(1, FIRST), (2, SECOND)][paid];
        title.settle(number, amount).unwrap();
        kit.store_title(&title);
    }
    let sale = sales[load].clone();
    match how {
        Undo::Cancel => {
            CancelSaleUseCase::new(kit.repositories.clone())
                .handle(&kit.owner(), CancelSaleRequest { id: sale.id() })
                .await
                .unwrap();
        }
        Undo::Split => {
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
                    allocations: Vec::new(),
                    remainder_price_per_sack: None,
                    confirm_over_contract: false,
                    confirm_end_allocations: true,
                    correction: paid.map(|_| "Carga lançada no contrato errado".to_string()),
                },
            )
            .await
            .unwrap();
        }
        Undo::Ticket => {
            let mut changes = Changes::default();
            let cause = asked_by(&kit.owner(), ReversalReason::TicketReversed);
            undo_sale(&kit.repositories, &kit.owner(), sale, cause, &mut changes)
                .await
                .unwrap();
            return open(&receivable(
                changes.titles.iter().map(|title| title.entity().clone()),
            ));
        }
    }
    open(&receivable(kit.store.live_titles()))
}

#[tokio::test]
async fn an_undone_load_leaves_its_own_due_date() {
    let dues = [date("2026-04-09"), date("2026-04-19")];
    for how in [Undo::Cancel, Undo::Ticket, Undo::Split] {
        for (load, paid, left) in [
            (1, None, [FIRST, 0]),
            (0, None, [0, SECOND]),
            (1, Some(0), [0, 0]),
            (0, Some(1), [0, 0]),
        ] {
            assert_eq!(
                undone(how, load, paid).await,
                [(dues[0], left[0]), (dues[1], left[1])]
            );
        }
    }
}

#[tokio::test]
async fn a_partly_paid_load_is_still_the_one_undone() {
    for (load, left) in [(0, [0, 4_200_000]), (1, [6_800_000, 0])] {
        let Loads { kit, sales } = two_loads().await;
        let mut title = receivable(kit.store.live_titles());
        title.settle(load as i16 + 1, 1_000_000).unwrap();
        kit.store_title(&title);

        CancelSaleUseCase::new(kit.repositories.clone())
            .handle(
                &kit.owner(),
                CancelSaleRequest {
                    id: sales[load].id(),
                },
            )
            .await
            .unwrap();

        assert_eq!(
            open(&receivable(kit.store.live_titles())),
            [(date("2026-04-09"), left[0]), (date("2026-04-19"), left[1])]
        );
    }
}

#[test]
fn a_changed_term_or_a_moved_installment_never_makes_what_is_left_due_sooner() {
    let kit = Kit::new();
    let contract = kit.contract(
        ContractKind::Sale,
        2_000,
        Pricing::ToBeFixed,
        PaymentModality::Term,
        Some(30),
        None,
    );
    let fixation = kit.fixation(&contract, 1_000, 13_000, "2026-03-10");
    for (first_due, undone_due, undone, left) in [
        ("2026-04-30", "2026-04-09", FIRST, [SECOND, 0]),
        ("2026-04-30", "2026-04-09", SECOND, [FIRST, 0]),
        ("2026-04-09", "2026-04-19", FIRST, [0, SECOND]),
    ] {
        let mut title = fixation_title(
            &fixation,
            &contract,
            None,
            Uuid::now_v7(),
            date(first_due),
            FIRST,
        )
        .unwrap();
        title.grow_due(date("2026-04-19"), SECOND).unwrap();

        title
            .reverse(ReversalDraft {
                settled_on: today(),
                reason: ReversalReason::FixationReleased,
                month_closed: false,
                created_by: None,
                sale_id: Some(Uuid::now_v7()),
                amount: Some(undone),
                due_on: Some(date(undone_due)),
            })
            .unwrap();

        assert_eq!(
            open(&title),
            [(date(first_due), left[0]), (date("2026-04-19"), left[1])]
        );
    }
}
