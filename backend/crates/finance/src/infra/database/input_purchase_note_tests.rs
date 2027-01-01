//! One note opens one purchase of supplies at a time, and none beside one of grain or a bill,
//! against PostgreSQL (#184, AC-9 to AC-11 and AC-15).
use std::sync::Arc;

use shared_kernel::events::ActionPerformed;
use shared_kernel::{Detailed, DetailedStatus, DomainError, UseCaseError};
use sqlx::PgPool;
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::fiscal_note_titles::find_input_purchase_of_note;
use super::purchase_note_tests::Case;
use super::testing::{reapply_after, revert_after};
use crate::application::ports::fiscal_note_reader::NoteOperationKind;
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{date, inbox};
use crate::application::usecases::input_purchase::register::{
    InputItemInput, RegisterInputPurchaseRequest, RegisterInputPurchaseUseCase,
};
use crate::application::usecases::title::InstallmentInput;
use crate::enterprise::entities::input_purchase::InputPurchase;
use crate::enterprise::entities::purchase::PurchaseNote;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const BEFORE: &str = "20270318100000";
const DOWN: &str =
    include_str!("../../../migrations/20270319100000_create_input_purchase_fiscal_notes.down.sql");

impl Case {
    /// Of the note's amount, already confirmed beside what the supplier has.
    async fn supply(&self, invoice_id: Option<Uuid>) -> Result<InputPurchase, UseCaseError> {
        RegisterInputPurchaseUseCase::new(
            self.docs.repositories.clone(),
            self.docs.kit.ports.clone(),
        )
        .opened_from(invoice_id, self.notes.clone())
        .confirming_duplicate(true)
        .handle(
            &self.docs.owner(),
            RegisterInputPurchaseRequest {
                retry: None,
                supplier_id: self.docs.kit.supplier,
                invoice_number: None,
                purchased_on: date("2026-03-10"),
                category_id: self.docs.expense.id(),
                items: vec![InputItemInput {
                    product_id: self.docs.kit.diesel.id,
                    quantity: 1_000,
                    cost: 120_000,
                }],
                installments: Some(vec![InstallmentInput {
                    due_on: date("2026-12-10"),
                    amount: 120_000,
                }]),
                paid_from: None,
                freight: None,
                purchase_request_id: None,
                purchase_request_version: None,
                awaits_delivery: false,
            },
        )
        .await
        .map(|response| response.data)
    }

    fn link_supplies(&self, invoice_id: Uuid, id: Uuid) {
        self.notes
            .change(self.docs.company_id(), invoice_id, |note| {
                note.operation = Some((NoteOperationKind::InputPurchase, id));
            });
    }

    async fn supplied(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM finance.input_purchases WHERE company_id = $1")
            .bind(self.docs.company_id())
            .fetch_one(&self.docs.pool)
            .await
            .unwrap()
    }

    async fn holding_supplies(&self, invoice_id: Uuid) -> Vec<Uuid> {
        sqlx::query_scalar(
            "SELECT input_purchase_id FROM finance.input_purchase_fiscal_notes
             WHERE invoice_id = $1 AND released_at IS NULL",
        )
        .bind(invoice_id)
        .fetch_all(&self.docs.pool)
        .await
        .unwrap()
    }

    /// The purchase of supplies fiscal is told of, its status, and whether the note opened it.
    async fn told_supplies(
        &self,
        invoice_id: Uuid,
        linked: Option<Uuid>,
    ) -> Option<(Uuid, String, bool)> {
        find_input_purchase_of_note(&self.docs.pool, self.docs.company_id(), invoice_id, linked)
            .await
            .unwrap()
            .map(|purchase| (purchase.id, purchase.status, purchase.opened_from_note))
    }

    async fn undo_supplies(&self, mut purchase: InputPurchase, bill_kept: bool) {
        purchase.undo(bill_kept);
        let mut changes = Changes::audited(ActionPerformed::new(
            &self.docs.system(),
            "finance.test",
            "input_purchase",
            purchase.id(),
        ));
        changes.input_purchases.push(Stored::Changed(purchase));
        let written = self.docs.repositories.unit_of_work.commit(changes).await;
        assert!(written.unwrap());
    }
}

/// The code, and the purchase of supplies and of grain it names.
fn refusal<T>(refused: Result<T, UseCaseError>) -> (&'static str, Option<Uuid>, Option<Uuid>) {
    match refused.err().unwrap() {
        UseCaseError::Detailed(refusal) => {
            (refusal.code, refusal.input_purchase_id, refusal.purchase_id)
        }
        UseCaseError::Domain(DomainError::Rule { code, .. }) => (code, None, None),
        other => panic!("{other:?}"),
    }
}

#[sqlx::test(migrations = false)]
async fn two_people_from_the_same_note_save_one_purchase_of_supplies(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;

    let (first, second, ()) = tokio::join!(
        case.supply(Some(invoice_id)),
        case.supply(Some(invoice_id)),
        case.release(holder, 2)
    );

    let (saved, refused) = match (first, second) {
        (Ok(saved), refused @ Err(_)) | (refused @ Err(_), Ok(saved)) => (saved, refused),
        both => panic!("{both:?}"),
    };
    assert_eq!(
        refusal(refused),
        ("invoice_has_purchase", Some(saved.id()), None)
    );
    assert_eq!(case.supplied().await, 1);
    let stored = case
        .docs
        .repositories
        .input_purchases
        .find(case.docs.company_id(), saved.id())
        .await
        .unwrap()
        .unwrap();
    let note = PurchaseNote {
        invoice_id,
        number: "4821".to_string(),
    };
    assert_eq!(stored.fiscal_note(), Some(&note));
}

#[sqlx::test(migrations = false)]
async fn supplies_and_a_bill_of_the_same_note_at_once_save_one(pool: PgPool) {
    let case = Case::new(&pool).await;

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.bill(invoice_id).await
    };
    let (bought, billed, ()) = tokio::join!(
        case.supply(Some(invoice_id)),
        later,
        case.release(holder, 2)
    );
    bought.unwrap();
    assert_eq!(refusal(billed), ("invoice_operation_has_title", None, None));

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.supply(Some(invoice_id)).await
    };
    let (billed, bought, ()) = tokio::join!(case.bill(invoice_id), later, case.release(holder, 2));
    assert!(billed.unwrap().created);
    assert_eq!(refusal(bought), ("invoice_has_title", None, None));
    assert_eq!(case.supplied().await, 1);
}

#[sqlx::test(migrations = false)]
async fn supplies_and_grain_of_the_same_note_at_once_save_one(pool: PgPool) {
    let case = Case::new(&pool).await;

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.buy(Some(invoice_id)).await
    };
    let (supplied, bought, ()) = tokio::join!(
        case.supply(Some(invoice_id)),
        later,
        case.release(holder, 2)
    );
    let id = supplied.unwrap().id();
    assert_eq!(refusal(bought), ("invoice_has_purchase", Some(id), None));

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.supply(Some(invoice_id)).await
    };
    let (bought, supplied, ()) =
        tokio::join!(case.buy(Some(invoice_id)), later, case.release(holder, 2));
    let id = bought.unwrap().id();
    assert_eq!(refusal(supplied), ("invoice_has_purchase", None, Some(id)));
    assert_eq!(case.supplied().await, 1);
}

#[sqlx::test(migrations = false)]
async fn a_ticket_tied_between_the_check_and_the_register_refuses_only_supplies(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let tie = async {
        case.waiting(1).await;
        let tied = Detailed::new(
            DetailedStatus::UnprocessableEntity,
            "invoice_has_ticket",
            "Esta nota está ligada a um ticket da balança.",
        );
        case.notes.tie_late(invoice_id, tied);
        holder.commit().await.unwrap();
    };

    let (supplied, ()) = tokio::join!(case.supply(Some(invoice_id)), tie);

    assert_eq!(refusal(supplied), ("invoice_has_ticket", None, None));
    assert_eq!(case.supplied().await, 0);
    assert!(case.holding_supplies(invoice_id).await.is_empty());
    case.buy(Some(invoice_id)).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_canceled_purchase_of_supplies_frees_its_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let first = case.supply(Some(invoice_id)).await.unwrap();

    case.undo_supplies(first, false).await;
    assert!(case.holding_supplies(invoice_id).await.is_empty());

    let second = case.supply(Some(invoice_id)).await.unwrap().id();
    sqlx::query("UPDATE finance.input_purchases SET status = 'canceled' WHERE id = $1")
        .bind(second)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(case.holding_supplies(invoice_id).await, [second]);

    let third = case.supply(Some(invoice_id)).await.unwrap().id();
    assert_eq!(case.holding_supplies(invoice_id).await, [third]);
    assert_eq!(
        case.told_supplies(invoice_id, Some(second)).await,
        Some((third, "registered".to_string(), true))
    );
    let another_companys =
        find_input_purchase_of_note(&pool, Uuid::now_v7(), invoice_id, Some(third)).await;
    assert!(another_companys.unwrap().is_none());
}

/// Undone while its bill was being paid, it keeps the note until that payment is reversed. Linked
/// by hand or opened from the note, it counts the same.
#[sqlx::test(migrations = false)]
async fn supplies_undone_while_paid_keep_their_note_until_the_payment_is_reversed(pool: PgPool) {
    let case = Case::new(&pool).await;
    for opened in [true, false] {
        let invoice_id = case.note();
        let purchase = case.supply(opened.then_some(invoice_id)).await.unwrap();
        let id = purchase.id();
        case.link_supplies(invoice_id, id);
        let bill = case
            .docs
            .repositories
            .titles
            .by_origins(case.docs.company_id(), &[TitleOrigin::InputPurchase(id)])
            .await
            .unwrap()
            .remove(0);
        let payment = case.docs.settle(&bill, 40_000, 0, 0).await;
        case.undo_supplies(purchase, true).await;

        assert_eq!(
            case.told_supplies(invoice_id, Some(id)).await,
            Some((id, "reverted".to_string(), opened))
        );
        for refused in [
            refusal(case.supply(Some(invoice_id)).await),
            refusal(case.buy(Some(invoice_id)).await),
        ] {
            assert_eq!(refused, ("invoice_has_purchase", Some(id), None));
        }

        case.docs.reverse(&payment).await;

        assert_eq!(
            case.told_supplies(invoice_id, Some(id)).await,
            Some((id, "canceled".to_string(), opened))
        );
        let again = case.supply(Some(invoice_id)).await.unwrap().id();
        assert_eq!(case.holding_supplies(invoice_id).await, [again]);
    }
}

#[sqlx::test(migrations = false)]
async fn the_table_keeps_one_purchase_of_supplies_per_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    case.supply(Some(invoice_id)).await.unwrap();
    let another = case.supply(None).await.unwrap().id();

    let refused = sqlx::query(
        "INSERT INTO finance.input_purchase_fiscal_notes
           (input_purchase_id, company_id, invoice_id, number)
         VALUES ($1, $2, $3, '4821')",
    )
    .bind(another)
    .bind(case.docs.company_id())
    .bind(invoice_id)
    .execute(&pool)
    .await
    .unwrap_err();

    assert_eq!(
        refused.as_database_error().unwrap().constraint(),
        Some("input_purchase_fiscal_notes_invoice_key")
    );
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_the_notes_of_its_supplies_and_no_other(pool: PgPool) {
    let case = Case::new(&pool).await;
    let other = Case::new(&pool).await;
    let (gone, kept) = (case.note(), other.note());
    case.supply(Some(gone)).await.unwrap();
    let kept_purchase = other.supply(Some(kept)).await.unwrap().id();

    PurgeCompanyFinanceUseCase::new(
        Arc::new(PgCompanyDataRepository::new(pool.clone())),
        case.docs.repositories.unit_of_work.clone(),
        case.docs.kit.storage.clone(),
    )
    .handle(
        &case.docs.system(),
        PurgeCompanyFinanceRequest {
            inbox: inbox("finance.CompanyPurged"),
        },
    )
    .await
    .unwrap();

    assert!(case.holding_supplies(gone).await.is_empty());
    assert_eq!(other.holding_supplies(kept).await, [kept_purchase]);
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_taken_back_only_while_no_supplies_came_from_a_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    revert_after(&pool, BEFORE).await;
    reapply_after(&pool, BEFORE).await;
    let invoice_id = case.note();
    let purchase_id = case.supply(Some(invoice_id)).await.unwrap().id();

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("would lose which note"),
        "{refused}"
    );
    assert_eq!(case.holding_supplies(invoice_id).await, [purchase_id]);
}
