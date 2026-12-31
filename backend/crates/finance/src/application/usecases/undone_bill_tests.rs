//! What is left of the bill of an operation undone after a payment: nobody owes it (user, FIN-P3).
use shared_kernel::{DomainError, UseCaseError};

use super::encontro::{EncontroSideInput, RegisterEncontroRequest, RegisterEncontroUseCase};
use super::fixtures::{Kit, date, sacks};
use super::not_charged::can_not_charge;
use super::paid_by_other::register::{RegisterPaidByOtherRequest, RegisterPaidByOtherUseCase};
use super::reversal::owes_nothing_more;
use super::settlement::register::{RegisterSettlementRequest, RegisterSettlementUseCase};
use crate::enterprise::entities::purchase::{Purchase, PurchaseDraft};
use crate::enterprise::entities::title::{InstallmentDraft, Title, TitleDraft};
use crate::enterprise::value_objects::calendar::today;
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

/// The bill of 1.000 of a purchase undone after 400 of it were paid.
pub fn undone_bill(kit: &Kit) -> Title {
    let mut purchase = Purchase::new(PurchaseDraft {
        company_id: kit.company_id,
        producer_id: kit.producer,
        product_id: kit.soybean.id,
        quantity: sacks(10),
        purchased_on: date("2026-02-10"),
        purchased_at: None,
        harvest_id: None,
    })
    .unwrap();
    purchase.undo(true, None);
    let title = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Payable,
        partner_id: Some(kit.producer),
        description: "Compra de soja",
        category_id: kit.expense().id(),
        origin: TitleOrigin::Purchase(purchase.id()),
        installments: vec![InstallmentDraft {
            due_on: date("2026-03-10"),
            amount: 1_000,
        }],
    })
    .unwrap();
    kit.store.seed(|state| state.purchases.push(purchase));
    kit.store_title(&title);
    kit.pay(&title, 400)
}

fn code<T>(result: Result<T, UseCaseError>) -> &'static str {
    match result {
        Err(UseCaseError::Domain(DomainError::Rule { code, .. })) => code,
        Err(other) => panic!("expected a rule, got {other:?}"),
        Ok(_) => panic!("expected a rule, got a success"),
    }
}

async fn settle(kit: &Kit, title: &Title) -> Result<(), UseCaseError> {
    RegisterSettlementUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &kit.owner(),
            RegisterSettlementRequest {
                card_id: None,
                installments: None,
                retry: None,
                title_id: title.id(),
                version: None,
                installment_number: 1,
                account_id: kit.account("Caixa", 0).id(),
                amount: 100,
                interest: 0,
                discount: 0,
                settled_on: date("2026-04-10"),
            },
        )
        .await
        .map(|_| ())
}

#[tokio::test]
async fn the_bill_of_an_undone_operation_takes_no_payment_only_with_the_switch_on() {
    let kit = Kit::new();
    let bill = undone_bill(&kit);
    settle(&kit, &bill).await.unwrap();

    kit.store.seed(|state| state.undone_left_zero = true);

    assert_eq!(
        code(settle(&kit, &bill).await),
        "settlement_exceeds_installment"
    );
}

#[tokio::test]
async fn the_bill_of_an_undone_operation_is_not_offset_nor_forgiven_nor_marked_as_paid_by_other() {
    let kit = Kit::new();
    let bill = undone_bill(&kit);
    let debt = Title::new(TitleDraft {
        company_id: kit.company_id,
        kind: TitleKind::Receivable,
        partner_id: Some(kit.producer),
        description: "Dívida",
        category_id: kit.income().id(),
        origin: TitleOrigin::Manual,
        installments: vec![InstallmentDraft {
            due_on: date("2026-03-10"),
            amount: 1_000,
        }],
    })
    .unwrap();
    kit.store_title(&debt);
    let owner = kit.owner();
    assert!(
        can_not_charge(&kit.repositories, &owner, &bill)
            .await
            .unwrap()
    );
    kit.store.seed(|state| state.undone_left_zero = true);
    let side = |title: &Title| EncontroSideInput {
        title_id: title.id(),
        installment_number: 1,
        version: title.version(),
    };

    let offset = RegisterEncontroUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            RegisterEncontroRequest {
                payable: side(&bill),
                receivable: side(&debt),
                amount: 100,
                settled_on: today(),
                reason: "Acerto combinado com o produtor.".to_string(),
                retry: None,
            },
        )
        .await;
    let marked = RegisterPaidByOtherUseCase::new(kit.repositories.clone(), kit.ports.clone())
        .handle(
            &owner,
            RegisterPaidByOtherRequest {
                title_id: bill.id(),
                version: None,
                installment_number: 1,
                paid_on: date("2026-04-10"),
                reimburse: true,
                label_id: None,
                partner_id: Some(kit.supplier),
                retry: None,
            },
        )
        .await;

    assert_eq!(code(offset), "encontro_title_excluded");
    assert_eq!(code(marked), "installment_settled");
    assert!(
        !can_not_charge(&kit.repositories, &owner, &bill)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_bill_owed_to_who_paid_it_or_of_a_standing_operation_is_still_owed() {
    let kit = Kit::new();
    kit.store.seed(|state| state.undone_left_zero = true);
    let bill = undone_bill(&kit);
    assert!(owes_nothing_more(&kit.repositories, &bill).await.unwrap());

    let mut his = undone_bill(&kit);
    his.reimburse(1, kit.supplier, date("2026-04-10")).unwrap();
    kit.store_title(&his);
    assert!(!owes_nothing_more(&kit.repositories, &his).await.unwrap());

    let standing = kit.manual_title(TitleKind::Payable, "2026-04-10", 1_000);
    let standing = kit.pay(&standing, 400);
    assert!(
        !owes_nothing_more(&kit.repositories, &standing)
            .await
            .unwrap()
    );
}
