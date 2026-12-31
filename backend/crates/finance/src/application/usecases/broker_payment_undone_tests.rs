//! A payment of the broker undone after the load it was for was undone: his bill never asks for
//! what nobody owes, and a load that comes back is owed once.
use std::collections::BTreeSet;
use std::sync::Arc;

use shared_kernel::{Actor, DomainError, RepositoryError, UseCaseError};
use uuid::Uuid;

use super::encontro::{EncontroSideInput, RegisterEncontroRequest, RegisterEncontroUseCase};
use super::fixtures::{Kit, date};
use super::intercompany::register::{
    RegisterIntercompanyPaymentRequest, RegisterIntercompanyPaymentUseCase,
};
use super::intercompany::remove::{
    RemoveIntercompanyPaymentRequest, RemoveIntercompanyPaymentUseCase,
};
use super::not_charged::origin_guard::testing::not_charge;
use super::not_charged::reverse::{ReverseOffsetRequest, ReverseOffsetUseCase};
use super::paid_by_other::register::{RegisterPaidByOtherRequest, RegisterPaidByOtherUseCase};
use super::paid_by_other::undo::{UndoPaidByOtherRequest, UndoPaidByOtherUseCase};
use super::reversal_tests::{cancel, delivered, to_be_fixed, undoing};
use super::settlement::register::{RegisterSettlementRequest, RegisterSettlementUseCase};
use super::settlement::remove::{
    CORRECTION_OF_BROKER_PAYMENT, RemoveSettlementRequest, RemoveSettlementUseCase,
};
use super::sharing::Sharing;
use super::sharing::register_link::{RegisterSharingLinkRequest, RegisterSharingLinkUseCase};
use super::sharing::register_offer::{RegisterAccountOfferRequest, RegisterAccountOfferUseCase};
use crate::application::ports::fakes::owner_directory::FakeOwnerDirectory;
use crate::enterprise::entities::account::Account;
use crate::enterprise::entities::contract::Contract;
use crate::enterprise::entities::person_card_label::PersonCardLabel;
use crate::enterprise::entities::settlement::Settlement;
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::account_kind::AccountKind;
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::commission_rate::CommissionRate;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const REASON: &str = "Paguei a pessoa errada.";

pub(super) struct Brokered {
    pub(super) kit: Kit,
    pub(super) contract: Contract,
    brokerage_id: Uuid,
    account: Account,
}

/// The broker earns R$ 0,10 a sack.
pub(super) fn brokered() -> Brokered {
    let kit = Kit::new();
    let contract = to_be_fixed(&kit);
    let brokerage = kit.brokerage(&contract, CommissionRate::PerSack(10), Some("2026-06-30"));
    let account = kit.account("Caixa", 0);
    Brokered {
        brokerage_id: brokerage.id(),
        kit,
        contract,
        account,
    }
}

impl Brokered {
    /// The bill's amount and what is open of it.
    pub(super) fn bill(&self) -> Option<(i64, i64)> {
        self.kit
            .broker_payable(self.brokerage_id)
            .map(|bill| (bill.amount(), bill.open_amount()))
    }

    pub(super) fn payable(&self) -> Title {
        self.kit.broker_payable(self.brokerage_id).unwrap()
    }

    /// What each debit proposed to the broker is worth, the oldest first.
    pub(super) async fn debits(&self) -> Vec<i64> {
        self.kit
            .repositories
            .commissions
            .broker_debits(self.kit.company_id, self.brokerage_id)
            .await
            .unwrap()
            .iter()
            .map(|debit| debit.amount)
            .collect()
    }

    pub(super) async fn pay(&self, amount: i64) -> Settlement {
        self.pay_marked(amount, Vec::new()).await
    }

    pub(super) async fn pay_marked(
        &self,
        amount: i64,
        commissions: Vec<(Uuid, i64)>,
    ) -> Settlement {
        self.settle(self.payable().id(), amount, commissions).await
    }

    pub(super) async fn settle(
        &self,
        title_id: Uuid,
        amount: i64,
        commissions: Vec<(Uuid, i64)>,
    ) -> Settlement {
        RegisterSettlementUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .with_commissions(commissions)
            .handle(
                &self.kit.owner(),
                RegisterSettlementRequest {
                    card_id: None,
                    installments: None,
                    retry: None,
                    title_id,
                    version: None,
                    installment_number: 1,
                    account_id: self.account.id(),
                    amount,
                    interest: 0,
                    discount: 0,
                    settled_on: date("2026-04-10"),
                },
            )
            .await
            .unwrap()
            .data
    }

    pub(super) async fn reverse(&self, payment: &Settlement) -> Result<(), UseCaseError> {
        self.reverse_to(payment, None).await
    }

    pub(super) async fn reverse_to(
        &self,
        payment: &Settlement,
        to_correct: Option<bool>,
    ) -> Result<(), UseCaseError> {
        RemoveSettlementUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .stating_correction(to_correct)
            .handle(
                &self.kit.owner(),
                RemoveSettlementRequest {
                    id: payment.id(),
                    reason: REASON.to_string(),
                },
            )
            .await
            .map(|_| ())
    }

    /// An encontro of the broker's bill with one of ours to receive from him.
    pub(super) async fn offset_with(&self, owed: &Title, amount: i64) {
        let side = |title: &Title| EncontroSideInput {
            title_id: title.id(),
            installment_number: 1,
            version: title.version(),
        };
        RegisterEncontroUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .handle(
                &self.kit.owner(),
                RegisterEncontroRequest {
                    payable: side(&self.payable()),
                    receivable: side(owed),
                    amount,
                    settled_on: today(),
                    reason: "Acordo com o corretor".to_string(),
                    retry: None,
                },
            )
            .await
            .unwrap();
    }

    pub(super) async fn undo_offset(&self, title_id: Option<Uuid>) -> Title {
        let offset_id = self.kit.store.state().offsets[0].id();
        ReverseOffsetUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .for_title(title_id)
            .handle(
                &self.kit.owner(),
                ReverseOffsetRequest {
                    id: offset_id,
                    reason: REASON.to_string(),
                    version: self.payable().version(),
                },
            )
            .await
            .unwrap()
            .data
            .title
    }

    async fn paid_by(&self, label_id: Option<Uuid>, partner_id: Option<Uuid>) {
        RegisterPaidByOtherUseCase::new(self.kit.repositories.clone(), self.kit.ports.clone())
            .offering_credit()
            .handle(
                &self.kit.owner(),
                RegisterPaidByOtherRequest {
                    title_id: self.payable().id(),
                    version: None,
                    installment_number: 1,
                    paid_on: date("2026-04-10"),
                    reimburse: partner_id.is_some(),
                    label_id,
                    partner_id,
                    retry: None,
                },
            )
            .await
            .unwrap();
    }

    async fn undo_paid_by(&self) {
        UndoPaidByOtherUseCase::new(self.kit.repositories.clone())
            .handle(
                &self.kit.owner(),
                UndoPaidByOtherRequest {
                    title_id: self.payable().id(),
                    installment_number: 1,
                },
            )
            .await
            .unwrap();
    }

    /// The broker has nothing to give back. The load comes back: he is owed its R$ 50,00 once.
    async fn owed_once_when_the_load_comes_back(&self) {
        assert_eq!(self.bill(), None);
        assert_eq!(self.debits().await.iter().sum::<i64>(), 0);
        delivered(&self.kit, &self.contract, 500).await;
        assert_eq!(self.bill(), Some((5_000, 5_000)));
    }
}

#[tokio::test]
async fn a_payment_undone_after_its_load_takes_the_bill_with_it() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let payment = sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    assert_eq!(sold.bill(), Some((5_000, 0)));
    let bill = sold.payable();
    let before = sold.kit.store.actions().len();

    sold.reverse(&payment).await.unwrap();

    let actions = sold.kit.store.actions().split_off(before);
    let names: Vec<&str> = actions
        .iter()
        .map(|action| action.action.as_str())
        .collect();
    assert_eq!(names, ["finance.settlement.remove", "finance.title.remove"]);
    let removal = &actions[1];
    assert_eq!(removal.entity_id, bill.id());
    assert_eq!(removal.subject_ids, [sold.kit.broker]);
    assert_eq!(removal.personal_fields, ["/description"]);
    let settled = |state: &Option<serde_json::Value>| {
        state.as_ref().unwrap()["installments"][0]["settled"].clone()
    };
    assert_eq!(settled(&removal.before), 0);
    assert!(removal.after.as_ref().unwrap()["deleted_at"].is_string());
    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn a_bill_left_open_with_nothing_behind_it_is_not_added_to_the_load_that_comes_back() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    let mut bill = sold.payable();
    bill.unsettle(1, 5_000).unwrap();
    sold.kit.store_title(&bill);
    assert_eq!(sold.bill(), Some((5_000, 5_000)));

    delivered(&sold.kit, &sold.contract, 500).await;

    assert_eq!(sold.bill(), Some((5_000, 5_000)));
}

#[tokio::test]
async fn each_part_of_a_payment_undone_lowers_the_bill_by_what_it_was() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let first = sold.pay(3_000).await;
    let second = sold.pay(2_000).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.reverse(&second).await.unwrap();
    assert_eq!(sold.bill(), Some((3_000, 0)));
    sold.reverse(&first).await.unwrap();

    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn of_two_paid_loads_whichever_payment_is_undone_leaves_nothing_to_pay_again() {
    for (undone_first, left, debit) in [(true, 3_000, 0), (false, 5_000, 2_000)] {
        let sold = brokered();
        let sale = delivered(&sold.kit, &sold.contract, 500).await;
        delivered(&sold.kit, &sold.contract, 300).await;
        let first = sold.pay(5_000).await;
        let second = sold.pay(3_000).await;
        cancel(&sold.kit, &sale).await.unwrap();
        assert_eq!(sold.bill(), Some((8_000, 0)));
        assert_eq!(sold.debits().await, [5_000]);

        let payment = if undone_first { &first } else { &second };
        sold.reverse(payment).await.unwrap();

        assert_eq!(sold.bill(), Some((left, 0)));
        assert_eq!(sold.debits().await, [debit]);
    }
}

#[tokio::test]
async fn one_payment_of_two_loads_undone_leaves_the_standing_load_to_pay() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    delivered(&sold.kit, &sold.contract, 300).await;
    let payment = sold.pay(8_000).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.reverse(&payment).await.unwrap();

    assert_eq!(sold.bill(), Some((3_000, 3_000)));
}

#[tokio::test]
async fn a_payment_made_after_the_load_was_undone_is_of_the_standing_load() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let first = sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    delivered(&sold.kit, &sold.contract, 300).await;
    let later = sold.pay(3_000).await;
    assert_eq!(sold.bill(), Some((8_000, 0)));

    sold.reverse_to(&later, Some(true)).await.unwrap();
    assert_eq!(sold.bill(), Some((8_000, 3_000)));
    assert_eq!(sold.debits().await, [5_000]);

    sold.reverse(&first).await.unwrap();
    assert_eq!(sold.bill(), Some((3_000, 3_000)));
    assert_eq!(sold.debits().await, [0]);
}

#[tokio::test]
async fn a_payment_marked_on_a_standing_load_only_opens_it_again() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    delivered(&sold.kit, &sold.contract, 300).await;
    let commissions = sold.kit.commissions();
    let of = |value: i64| {
        let found = commissions
            .iter()
            .find(|commission| commission.value() == Some(value))
            .unwrap();
        vec![(found.id(), value)]
    };
    sold.pay_marked(5_000, of(5_000)).await;
    let standing = sold.pay_marked(3_000, of(3_000)).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.reverse(&standing).await.unwrap();

    assert_eq!(sold.bill(), Some((8_000, 3_000)));
    assert_eq!(sold.debits().await, [5_000]);
}

#[tokio::test]
async fn a_waiver_undone_after_the_load_takes_the_bill_with_it() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    not_charge(&sold.kit, &sold.payable(), 5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    assert!(sold.kit.store.state().broker_debit_proposals.is_empty());

    let answered = sold.undo_offset(None).await;

    assert!(answered.is_removed());
    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn an_offset_undone_after_the_load_takes_the_broker_s_bill_and_opens_the_other_one() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let owed = Title::new(TitleDraft {
        company_id: sold.kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(sold.kit.broker),
        description: "Venda de insumos",
        category_id: sold.kit.income().id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: date("2026-06-30"),
            amount: 5_000,
        }],
    })
    .unwrap();
    sold.kit.store_title(&owed);
    sold.offset_with(&owed, 5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.undo_offset(Some(sold.payable().id())).await;

    let titles = sold.kit.store.live_titles();
    let other = titles.iter().find(|title| title.id() == owed.id()).unwrap();
    assert_eq!(other.open_amount(), 5_000);
    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn a_payment_with_another_company_s_money_undone_after_the_load_takes_the_bill_with_it() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let (person, farm) = (Uuid::now_v7(), Uuid::now_v7());
    let owners = Arc::new(FakeOwnerDirectory::default());
    owners.company(sold.kit.company_id, "Cerealista Exemplo");
    owners.company(farm, "Fazenda Exemplo");
    owners.own(sold.kit.company_id, person);
    owners.own(farm, person);
    let sharing = Sharing {
        repositories: sold.kit.repositories.clone(),
        owners,
        credit_offered: false,
    };
    let owner_in = |company_id| Actor::user(None, person, company_id, true, BTreeSet::new());
    let account = Account::new(
        farm,
        "Caixa da fazenda",
        AccountKind::Cash,
        None,
        0,
        date("2026-01-01"),
    )
    .unwrap();
    sold.kit
        .store
        .seed(|state| state.accounts.push(account.clone()));
    let link = RegisterSharingLinkUseCase::new(sharing.clone())
        .handle(
            &owner_in(sold.kit.company_id),
            RegisterSharingLinkRequest { company_id: farm },
        )
        .await
        .unwrap();
    RegisterAccountOfferUseCase::new(sharing.clone())
        .handle(
            &owner_in(farm),
            RegisterAccountOfferRequest {
                link_id: link.id,
                account_id: account.id(),
            },
        )
        .await
        .unwrap();
    let paid = RegisterIntercompanyPaymentUseCase::new(sharing.clone())
        .handle(
            &owner_in(sold.kit.company_id),
            RegisterIntercompanyPaymentRequest {
                retry: None,
                installments: None,
                title_id: sold.payable().id(),
                installment_number: 1,
                account_id: account.id(),
                amount: 5_000,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-10"),
                version: None,
            },
        )
        .await
        .unwrap()
        .data;
    cancel(&sold.kit, &sale).await.unwrap();
    let before = sold.kit.store.actions().len();

    RemoveIntercompanyPaymentUseCase::new(sharing)
        .handle(
            &owner_in(farm),
            RemoveIntercompanyPaymentRequest {
                id: paid.id,
                reason: REASON.to_string(),
            },
        )
        .await
        .unwrap();

    let actions = sold.kit.store.actions().split_off(before);
    let removal = actions
        .iter()
        .find(|action| action.action == "finance.title.remove")
        .unwrap();
    assert_eq!(removal.company_id, Some(sold.kit.company_id));
    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn another_person_s_card_undone_after_the_load_takes_the_bill_with_it() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let label = PersonCardLabel::new(sold.kit.company_id, "Cartão da Pessoa Exemplo").unwrap();
    sold.kit
        .store
        .seed(|state| state.person_card_labels.push(label.clone()));
    sold.paid_by(Some(label.id()), None).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.undo_paid_by().await;

    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn who_paid_the_broker_is_owed_until_the_mark_is_undone() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    sold.paid_by(None, Some(sold.kit.producer)).await;
    let refund = sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();

    sold.reverse(&refund).await.unwrap();
    assert_eq!(sold.bill(), Some((5_000, 5_000)));
    assert_eq!(sold.debits().await, [5_000]);
    sold.undo_paid_by().await;

    sold.owed_once_when_the_load_comes_back().await;
}

#[tokio::test]
async fn a_correction_the_bill_would_not_take_back_changes_nothing() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let payment = sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    let commits = sold.kit.store.commits();

    let refused = sold.reverse_to(&payment, Some(true)).await;

    match refused {
        Err(UseCaseError::Domain(DomainError::Rule { code, message })) => {
            assert_eq!(code, "correction_of_undone_operation");
            assert_eq!(message, CORRECTION_OF_BROKER_PAYMENT);
        }
        other => panic!("expected the correction refused, got {other:?}"),
    }
    assert_eq!(sold.kit.store.commits(), commits);
    assert_eq!(sold.bill(), Some((5_000, 0)));
}

#[tokio::test]
async fn a_correction_goes_on_when_another_load_takes_the_same_payment() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let payment = sold.pay(5_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    delivered(&sold.kit, &sold.contract, 500).await;
    assert_eq!(sold.bill(), Some((10_000, 5_000)));

    sold.reverse_to(&payment, Some(true)).await.unwrap();

    assert_eq!(sold.bill(), Some((5_000, 5_000)));
    sold.pay(5_000).await;
    assert_eq!(sold.bill(), Some((5_000, 0)));
}

#[tokio::test]
async fn a_bill_due_in_a_closed_month_keeps_the_payment() {
    for amounts in [&[5_000][..], &[3_000, 2_000]] {
        let sold = brokered();
        let sale = delivered(&sold.kit, &sold.contract, 500).await;
        let mut payments = Vec::new();
        for amount in amounts {
            payments.push(sold.pay(*amount).await);
        }
        cancel(&sold.kit, &sale).await.unwrap();
        sold.kit
            .store
            .close_month(sold.kit.company_id, date("2026-06-01"));

        let refused = sold.reverse(&payments[0]).await;

        assert!(matches!(
            refused,
            Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-06-01")
        ));
        assert_eq!(sold.bill(), Some((5_000, 0)));
    }
}

#[tokio::test]
async fn a_load_undone_while_the_payment_is_undone_starts_again() {
    let sold = brokered();
    let sale = delivered(&sold.kit, &sold.contract, 500).await;
    let other = delivered(&sold.kit, &sold.contract, 300).await;
    let payment = sold.pay(8_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    let late = undoing(&sold.kit, &other).await;

    sold.reverse(&payment).await.unwrap();
    let refused = sold.kit.repositories.unit_of_work.commit(late).await;

    assert!(matches!(refused, Err(RepositoryError::Conflict(_))));
    cancel(&sold.kit, &other).await.unwrap();
    assert_eq!(sold.bill(), None);
    assert_eq!(sold.kit.store.state().broker_debit_proposals.len(), 1);
}

/// What was above the last load undone was only what the broker forgave, so it proposed no debit.
#[tokio::test]
async fn a_load_undone_without_a_new_debit_keeps_its_moment() {
    let sold = brokered();
    let old = delivered(&sold.kit, &sold.contract, 100).await;
    sold.pay(1_000).await;
    cancel(&sold.kit, &old).await.unwrap();
    delivered(&sold.kit, &sold.contract, 500).await;
    not_charge(&sold.kit, &sold.payable(), 5_000).await;
    let sale = delivered(&sold.kit, &sold.contract, 300).await;
    let payment = sold.pay(3_000).await;
    cancel(&sold.kit, &sale).await.unwrap();
    assert_eq!(sold.kit.store.state().broker_debit_proposals.len(), 1);
    assert_eq!(sold.bill(), Some((9_000, 0)));

    sold.reverse(&payment).await.unwrap();

    assert_eq!(sold.bill(), Some((6_000, 0)));
    assert_eq!(sold.debits().await, [1_000]);
}
