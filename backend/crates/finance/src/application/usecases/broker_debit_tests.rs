//! What a broker was proposed to give back, lowered when what he was paid is undone. The bills and
//! the answers of the debits are written here as a later release will.
use chrono::Utc;
use serde_json::json;
use shared_kernel::{DomainError, UseCaseError};
use uuid::Uuid;

use super::broker_payment_undone_tests::{Brokered, brokered};
use super::fixtures::date;
use super::not_charged::origin_guard::testing::not_charge;
use super::reversal_tests::{cancel, delivered};
use super::settlement::remove::CORRECTION_OF_BROKER_DEBIT;
use crate::enterprise::entities::broker_debit::BrokerDebitEvent;
use crate::enterprise::entities::commission::Commission;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{Installment, InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::broker_debit::BrokerDebitEventKind;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The broker received R$ 100,00 for two loads, in `payments`, and the one of R$ 40,00 was undone.
pub(super) async fn overpaid(payments: &[i64]) -> (Brokered, Vec<Settlement>) {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 400).await;
    delivered(&sold.kit, &sold.contract, 600).await;
    let mut paid = Vec::new();
    for amount in payments {
        paid.push(sold.pay(*amount).await);
    }
    cancel(&sold.kit, &sale).await.unwrap();
    assert_eq!(sold.debits().await, [4_000]);
    (sold, paid)
}

/// The answer to the debit proposed at `index`.
pub(super) fn decided(sold: &Brokered, index: usize, kind: BrokerDebitEventKind) {
    sold.kit.store.seed(|state| {
        let proposal = &state.broker_debit_proposals[index];
        let answer = BrokerDebitEvent {
            id: Uuid::now_v7(),
            company_id: proposal.company_id(),
            proposal_id: proposal.id(),
            seq: 1,
            kind,
            cause: None,
            amount: proposal.amount(),
            title_id: None,
            reason: (kind == BrokerDebitEventKind::Declined).then(|| "Acertado por fora".into()),
            created_by: Some(Uuid::now_v7()),
            created_at: Utc::now(),
        };
        state.broker_debit_events.push(answer);
    });
}

/// The first debit, confirmed, with its bill in installments of `amounts`.
pub(super) fn confirmed(sold: &Brokered, amounts: &[i64]) -> Title {
    let proposal_id = sold.kit.store.state().broker_debit_proposals[0].id();
    let bill = Title::new(TitleDraft {
        company_id: sold.kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(sold.kit.broker),
        description: "Devolução de comissão",
        category_id: sold.kit.income().id(),
        origin: TitleOrigin::BrokerDebit(proposal_id),
        installments: ["2026-07-10", "2026-08-10"]
            .iter()
            .zip(amounts)
            .map(|(due_on, amount)| InstallmentDraft {
                due_on: date(due_on),
                amount: *amount,
            })
            .collect(),
    })
    .unwrap();
    sold.kit.store_title(&bill);
    decided(sold, 0, BrokerDebitEventKind::Confirmed);
    bill
}

fn changes(sold: &Brokered) -> Vec<(&'static str, i64)> {
    let state = sold.kit.store.state();
    state
        .broker_debit_events
        .iter()
        .map(|event| (event.kind.as_str(), event.amount))
        .collect()
}

/// The debit's bill, while it stands.
fn standing(sold: &Brokered, bill: &Title) -> Option<Title> {
    sold.kit
        .store
        .live_titles()
        .into_iter()
        .find(|title| title.id() == bill.id())
}

fn installments(sold: &Brokered, bill: &Title) -> Vec<i64> {
    standing(sold, bill)
        .iter()
        .flat_map(Title::installments)
        .map(Installment::amount)
        .collect()
}

#[tokio::test]
async fn undoing_the_whole_payment_cancels_the_debit() {
    let (sold, paid) = overpaid(&[10_000]).await;
    let proposal_id = sold.kit.store.state().broker_debit_proposals[0].id();

    sold.reverse(&paid[0]).await.unwrap();

    assert_eq!(changes(&sold), [("canceled", 0)]);
    let action = sold.kit.store.actions().pop().unwrap();
    assert_eq!(action.action, "finance.title.update");
    assert_eq!(
        action.after.unwrap()["commissions"][0]["broker_debit_changes"],
        json!([{
            "id": proposal_id,
            "kind": "canceled",
            "cause": "payment_undone",
            "amount_before": 4_000,
            "amount_after": 0,
            "title_id": null,
        }])
    );
}

#[tokio::test]
async fn undoing_ten_of_a_hundred_leaves_thirty() {
    let (sold, paid) = overpaid(&[1_000, 9_000]).await;

    sold.reverse(&paid[0]).await.unwrap();

    assert_eq!(changes(&sold), [("reduced", 3_000)]);
    assert_eq!(sold.debits().await, [3_000]);
}

#[tokio::test]
async fn he_gives_back_only_what_he_was_paid_in_money() {
    for forgiveness_undone in [true, false] {
        let sold = brokered();
        let sale = delivered(&sold.kit, &sold.contract, 500).await;
        let payment = sold.pay(2_000).await;
        not_charge(&sold.kit, &sold.payable(), 3_000).await;
        cancel(&sold.kit, &sale).await.unwrap();
        assert_eq!(sold.debits().await, [2_000]);

        let left = if forgiveness_undone {
            sold.undo_offset(None).await;
            (2_000, 2_000)
        } else {
            sold.reverse(&payment).await.unwrap();
            (3_000, 0)
        };

        assert_eq!(sold.bill(), Some((left.0, 0)));
        assert_eq!(sold.debits().await, [left.1]);
    }
}

#[tokio::test]
async fn what_he_forgave_is_not_asked_back_after_an_older_debit() {
    let sold = brokered();
    let paid = delivered(&sold.kit, &sold.contract, 500).await;
    let payment = sold.pay(5_000).await;
    cancel(&sold.kit, &paid).await.unwrap();
    let forgiven = delivered(&sold.kit, &sold.contract, 300).await;
    not_charge(&sold.kit, &sold.payable(), 3_000).await;

    cancel(&sold.kit, &forgiven).await.unwrap();
    assert_eq!(sold.debits().await, [5_000]);
    sold.reverse(&payment).await.unwrap();

    assert_eq!(sold.debits().await, [0]);
}

/// R$ 40,00 paid for a load undone and R$ 30,00 forgiven of another one undone: without the
/// payment, nobody got money for nothing, and the load that stands is owed whole.
#[tokio::test]
async fn what_he_forgave_of_a_load_undone_keeps_no_debit_of_another() {
    let sold = brokered();
    let paid = delivered(&sold.kit, &sold.contract, 400).await;
    let payment = sold.pay(4_000).await;
    cancel(&sold.kit, &paid).await.unwrap();
    let forgiven = delivered(&sold.kit, &sold.contract, 300).await;
    not_charge(&sold.kit, &sold.payable(), 3_000).await;
    cancel(&sold.kit, &forgiven).await.unwrap();
    delivered(&sold.kit, &sold.contract, 500).await;
    assert_eq!(sold.debits().await, [4_000]);
    assert_eq!(sold.bill(), Some((12_000, 5_000)));

    sold.reverse(&payment).await.unwrap();

    assert_eq!(sold.debits().await, [0]);
    assert_eq!(sold.bill(), Some((8_000, 5_000)));
}

/// R$ 30,00 forgiven of a load that stands and R$ 50,00 paid for one undone: he gives back the
/// R$ 50,00, then what is left of them.
#[tokio::test]
async fn what_he_forgave_of_a_load_that_stands_lowers_no_debit() {
    let sold = brokered();
    delivered(&sold.kit, &sold.contract, 300).await;
    not_charge(&sold.kit, &sold.payable(), 3_000).await;
    let undone = delivered(&sold.kit, &sold.contract, 500).await;
    let first = sold.pay(1_000).await;
    sold.pay(4_000).await;

    cancel(&sold.kit, &undone).await.unwrap();
    assert_eq!(sold.debits().await, [5_000]);
    assert_eq!(sold.bill(), Some((8_000, 0)));
    sold.reverse(&first).await.unwrap();

    assert_eq!(sold.debits().await, [4_000]);
    assert_eq!(sold.bill(), Some((7_000, 0)));
}

/// R$ 30,00 forgiven before the loads a forgiveness closed were written, and R$ 50,00 paid for the
/// next load. It counts whole as of loads undone, so he may be asked for less, never for more.
#[tokio::test]
async fn an_older_forgiveness_is_never_asked_back() {
    for (forgiven_undone, asked) in [(true, vec![]), (false, vec![2_000])] {
        let sold = brokered();
        let forgiven = delivered(&sold.kit, &sold.contract, 300).await;
        not_charge(&sold.kit, &sold.payable(), 3_000).await;
        sold.kit.store.seed(|state| state.commission_marks.clear());
        let paid = delivered(&sold.kit, &sold.contract, 500).await;
        sold.pay(5_000).await;

        let undone = if forgiven_undone { &forgiven } else { &paid };
        cancel(&sold.kit, undone).await.unwrap();

        assert_eq!(sold.debits().await, asked);
    }
}

/// The same R$ 35,00 paid and R$ 35,00 forgiven of loads of R$ 30,00 and R$ 40,00: whichever came
/// first closed the load undone.
#[tokio::test]
async fn what_came_first_closed_the_oldest_load() {
    for (forgiven_first, asked) in [(false, vec![3_000]), (true, vec![])] {
        let sold = brokered();
        let undone = delivered(&sold.kit, &sold.contract, 300).await;
        delivered(&sold.kit, &sold.contract, 400).await;
        if forgiven_first {
            not_charge(&sold.kit, &sold.payable(), 3_500).await;
            sold.pay(3_500).await;
        } else {
            sold.pay(3_500).await;
            not_charge(&sold.kit, &sold.payable(), 3_500).await;
        }

        cancel(&sold.kit, &undone).await.unwrap();

        assert_eq!(sold.debits().await, asked);
        assert_eq!(sold.bill(), Some((7_000, 0)));
    }
}

/// R$ 40,00 and R$ 50,00 paid for loads undone, and R$ 30,00 forgiven of one that stands: the debits
/// follow the money alone.
#[tokio::test]
async fn two_debits_beside_a_forgiven_load_follow_the_money() {
    let sold = brokered();
    let first = delivered(&sold.kit, &sold.contract, 400).await;
    let payment = sold.pay(4_000).await;
    delivered(&sold.kit, &sold.contract, 300).await;
    not_charge(&sold.kit, &sold.payable(), 3_000).await;
    cancel(&sold.kit, &first).await.unwrap();
    let second = delivered(&sold.kit, &sold.contract, 500).await;
    let half = sold.pay(2_500).await;
    sold.pay(2_500).await;
    cancel(&sold.kit, &second).await.unwrap();
    assert_eq!(sold.debits().await, [4_000, 5_000]);

    sold.reverse(&payment).await.unwrap();
    assert_eq!(sold.debits().await, [4_000, 1_000]);
    sold.reverse(&half).await.unwrap();

    assert_eq!(sold.debits().await, [2_500, 0]);
    assert_eq!(sold.bill(), Some((5_500, 0)));
}

/// R$ 60,00 paid for loads of R$ 30,00, R$ 40,00 and R$ 50,00. Without the first one they pay the
/// second and R$ 20,00 of the third, of which he then forgives R$ 15,00. Without the second one too,
/// the third costs R$ 35,00 and he gives back R$ 25,00.
#[tokio::test]
async fn what_he_forgives_is_of_the_loads_open_then() {
    let sold = brokered();
    let first = delivered(&sold.kit, &sold.contract, 300).await;
    let second = delivered(&sold.kit, &sold.contract, 400).await;
    delivered(&sold.kit, &sold.contract, 500).await;
    sold.pay(6_000).await;
    cancel(&sold.kit, &first).await.unwrap();
    assert!(sold.debits().await.is_empty());
    not_charge(&sold.kit, &sold.payable(), 1_500).await;

    cancel(&sold.kit, &second).await.unwrap();

    assert_eq!(sold.debits().await, [2_500]);
    assert_eq!(sold.bill(), Some((7_500, 0)));
}

#[tokio::test]
async fn what_he_forgives_is_written_load_by_load() {
    let sold = brokered();
    delivered(&sold.kit, &sold.contract, 300).await;
    delivered(&sold.kit, &sold.contract, 400).await;
    sold.pay(1_000).await;

    not_charge(&sold.kit, &sold.payable(), 5_000).await;

    let ids: Vec<Uuid> = sold.kit.commissions().iter().map(Commission::id).collect();
    let marks: Vec<(Uuid, i64)> = sold
        .kit
        .store
        .state()
        .commission_marks
        .iter()
        .map(|mark| (mark.commission_id, mark.amount))
        .collect();
    assert_eq!(marks, [(ids[0], 2_000), (ids[1], 3_000)]);
    let action = sold.kit.store.actions().pop().unwrap();
    assert_eq!(action.action, "finance.title.not_charged");
    assert_eq!(
        action.after.unwrap()["settlements"][0]["commissions"],
        json!([
            { "commission_id": ids[0], "amount": 2_000 },
            { "commission_id": ids[1], "amount": 3_000 },
        ])
    );
}

#[tokio::test]
async fn the_newest_debit_falls_first_and_a_refused_one_last() {
    for (refused, left) in [(false, [3_000, 500]), (true, [0, 3_500])] {
        let sold = brokered();
        let first = delivered(&sold.kit, &sold.contract, 300).await;
        let second = delivered(&sold.kit, &sold.contract, 400).await;
        sold.pay(3_500).await;
        let payment = sold.pay(3_500).await;
        for sale in [&first, &second] {
            cancel(&sold.kit, sale).await.unwrap();
        }
        assert_eq!(sold.debits().await, [3_000, 4_000]);
        if refused {
            decided(&sold, 1, BrokerDebitEventKind::Declined);
        }

        sold.reverse(&payment).await.unwrap();

        assert_eq!(sold.debits().await, left);
    }
}

#[tokio::test]
async fn the_debit_of_the_load_the_payment_was_marked_on_falls_first() {
    let sold = brokered();
    let first = delivered(&sold.kit, &sold.contract, 300).await;
    let commission_id = sold.kit.commissions()[0].id();
    let second = delivered(&sold.kit, &sold.contract, 400).await;
    let marked = sold.pay_marked(3_000, vec![(commission_id, 3_000)]).await;
    sold.pay(4_000).await;
    for sale in [&first, &second] {
        cancel(&sold.kit, sale).await.unwrap();
    }

    sold.reverse(&marked).await.unwrap();

    assert_eq!(sold.debits().await, [0, 4_000]);
}

#[tokio::test]
async fn a_confirmed_debit_falls_with_its_bill() {
    let (sold, paid) = overpaid(&[1_000, 9_000]).await;
    let bill = confirmed(&sold, &[4_000]);

    sold.reverse(&paid[0]).await.unwrap();
    assert_eq!(installments(&sold, &bill), [3_000]);
    let before = sold.kit.store.actions().len();
    sold.reverse(&paid[1]).await.unwrap();

    assert_eq!(standing(&sold, &bill), None);
    assert_eq!(
        changes(&sold),
        [("confirmed", 4_000), ("reduced", 3_000), ("canceled", 0)]
    );
    let actions = sold.kit.store.actions().split_off(before);
    let names: Vec<&str> = actions
        .iter()
        .map(|action| action.action.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "finance.settlement.remove",
            "finance.title.update",
            "finance.title.remove"
        ]
    );
    assert_eq!(actions[2].entity_id, bill.id());
    assert_eq!(actions[2].subject_ids, [sold.kit.broker]);
}

#[tokio::test]
async fn a_split_bill_falls_from_the_last_installment() {
    let (sold, paid) = overpaid(&[1_000, 1_000, 8_000]).await;
    let bill = confirmed(&sold, &[2_500, 1_500]);

    sold.reverse(&paid[0]).await.unwrap();
    assert_eq!(installments(&sold, &bill), [2_500, 500]);
    sold.reverse(&paid[1]).await.unwrap();

    assert_eq!(installments(&sold, &bill), [2_000]);
}

/// The bill is written all the same: who receives it in the same instant starts again.
#[tokio::test]
async fn a_debit_already_received_stays_for_a_person_to_check() {
    let (sold, paid) = overpaid(&[10_000]).await;
    let bill = confirmed(&sold, &[4_000]);
    sold.settle(bill.id(), 1_500, Vec::new()).await;
    let received = standing(&sold, &bill).unwrap();

    sold.reverse(&paid[0]).await.unwrap();

    assert_eq!(changes(&sold), [("confirmed", 4_000), ("to_check", 0)]);
    let kept = standing(&sold, &bill).unwrap();
    assert_eq!((kept.amount(), kept.settled()), (4_000, 1_500));
    assert_eq!(kept.version(), received.version() + 1);
}

#[tokio::test]
async fn undoing_the_receipt_of_a_debit_to_check_levels_its_bill() {
    for (undone, kind, left) in [(0, "reduced", 3_000), (1, "canceled", 0)] {
        let (sold, paid) = overpaid(&[1_000, 9_000]).await;
        let bill = confirmed(&sold, &[4_000]);
        let receipt = sold.settle(bill.id(), 1_500, Vec::new()).await;
        sold.reverse(&paid[undone]).await.unwrap();
        assert_eq!(installments(&sold, &bill), [4_000]);

        sold.reverse(&receipt).await.unwrap();

        assert_eq!(
            changes(&sold),
            [("confirmed", 4_000), ("to_check", left), (kind, left)]
        );
        assert_eq!(installments(&sold, &bill).iter().sum::<i64>(), left);
    }
}

#[tokio::test]
async fn an_undone_encontro_of_the_brokers_bill_with_his_debit_levels_once() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 400).await;
    let payment = sold.pay(4_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    let bill = confirmed(&sold, &[4_000]);
    delivered(&sold.kit, &sold.contract, 300).await;
    sold.offset_with(&bill, 3_000).await;
    sold.reverse(&payment).await.unwrap();
    assert_eq!(sold.bill(), Some((3_000, 0)));
    assert_eq!(changes(&sold), [("confirmed", 4_000), ("to_check", 0)]);

    sold.undo_offset(Some(sold.payable().id())).await;

    assert_eq!(sold.bill(), Some((3_000, 3_000)));
    assert_eq!(standing(&sold, &bill), None);
    assert_eq!(changes(&sold)[2..], [("canceled", 0)]);
}

#[tokio::test]
async fn correcting_a_receipt_the_debit_would_not_take_back_changes_nothing() {
    let (sold, paid) = overpaid(&[1_000, 9_000]).await;
    let bill = confirmed(&sold, &[4_000]);
    let receipt = sold.settle(bill.id(), 4_000, Vec::new()).await;
    sold.reverse(&paid[0]).await.unwrap();
    let commits = sold.kit.store.commits();

    let refused = sold.reverse_to(&receipt, Some(true)).await;

    match refused {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "correction_of_undone_operation");
            assert_eq!(message, CORRECTION_OF_BROKER_DEBIT);
        }
        other => panic!("expected the correction refused, got {other:?}"),
    }
    assert_eq!(sold.kit.store.commits(), commits);
}

#[tokio::test]
async fn a_debit_due_in_a_closed_month_keeps_the_payment() {
    let (sold, paid) = overpaid(&[10_000]).await;
    let bill = confirmed(&sold, &[4_000]);
    sold.kit
        .store
        .close_month(sold.kit.company_id, date("2026-07-01"));

    let refused = sold.reverse(&paid[0]).await;

    assert!(matches!(
        refused,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-07-01")
    ));
    assert_eq!(sold.bill(), Some((10_000, 0)));
    assert_eq!(standing(&sold, &bill), Some(bill));
    assert_eq!(sold.debits().await, [4_000]);
}
