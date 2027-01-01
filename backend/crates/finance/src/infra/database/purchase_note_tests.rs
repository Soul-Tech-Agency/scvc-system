//! One note opens one purchase at a time, against PostgreSQL (#154, ADR 0060): the keys two
//! requests wait on, the row that holds the note, and what frees it.
use std::sync::Arc;
use std::time::Duration;

use shared_kernel::events::ActionPerformed;
use shared_kernel::idempotency::RequestKey;
use shared_kernel::nfe::{CompanyRole, Duplicata};
use shared_kernel::period_lock::period_key;
use shared_kernel::{Actor, DomainError, UseCaseError};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::company_data_repository::PgCompanyDataRepository;
use super::document_tests::Docs;
use super::fiscal_note_titles::find_purchase_of_note;
use super::testing::{reapply_after, revert_after};
use crate::application::ports::fakes::fiscal_note_reader::FakeFiscalNoteReader;
use crate::application::ports::fiscal_note_reader::{NoteForTitle, NoteMark, NoteOperationKind};
use crate::application::repositories::traits::unit_of_work::{Changes, Stored};
use crate::application::usecases::company::purge::{
    PurgeCompanyFinanceRequest, PurgeCompanyFinanceUseCase,
};
use crate::application::usecases::fixtures::{date, inbox, sacks};
use crate::application::usecases::purchase::register::{
    RegisterPurchaseRequest, RegisterPurchaseUseCase,
};
use crate::application::usecases::title::from_fiscal_note::{
    CreateTitleFromFiscalNoteRequest, CreateTitleFromFiscalNoteResponse,
    CreateTitleFromFiscalNoteUseCase, FromNoteDeps, TitleDraftFromFiscalNoteUseCase,
    TitleDraftRequest,
};
use crate::enterprise::entities::purchase::{Purchase, PurchaseNote};
use crate::enterprise::value_objects::title_kind::TitleKind;
use crate::enterprise::value_objects::title_origin::TitleOrigin;

const WAIT: Duration = Duration::from_secs(30);
const BEFORE: &str = "20270311100000";
const DOWN: &str =
    include_str!("../../../migrations/20270312100000_create_purchase_fiscal_notes.down.sql");

pub(super) struct Case {
    pub(super) docs: Docs,
    pub(super) notes: Arc<FakeFiscalNoteReader>,
}

impl Case {
    pub(super) async fn new(pool: &PgPool) -> Self {
        let docs = Docs::new(pool).await;
        docs.kit.stock.set(
            docs.company_id(),
            docs.kit.soybean.id,
            Some(docs.kit.producer),
            Some(docs.kit.harvest.id),
            sacks(1_000),
        );
        Self {
            docs,
            notes: Arc::default(),
        }
    }

    /// A note of the producer, with one duplicata.
    pub(super) fn note(&self) -> Uuid {
        let invoice_id = Uuid::now_v7();
        self.notes.insert(
            self.docs.company_id(),
            NoteForTitle {
                invoice_id,
                number: "4821".to_string(),
                issued_on: date("2026-03-09"),
                recorded_month: None,
                total: 120_000,
                company_role: CompanyRole::Recipient,
                cte: false,
                partner_id: Some(self.docs.kit.producer),
                duplicatas: vec![Duplicata {
                    position: 1,
                    number: None,
                    due_on: date("2026-12-10"),
                    amount: 120_000,
                }],
                operation: None,
                mark: NoteMark::Verified,
                xml_sha256: Some("a".repeat(64)),
                active: true,
            },
        );
        invoice_id
    }

    fn link(&self, invoice_id: Uuid, purchase_id: Uuid) {
        self.notes
            .change(self.docs.company_id(), invoice_id, |note| {
                note.operation = Some((NoteOperationKind::Purchase, purchase_id));
            });
    }

    async fn buy_as(
        &self,
        actor: &Actor,
        invoice_id: Option<Uuid>,
        retry: Option<RequestKey>,
    ) -> Result<Purchase, UseCaseError> {
        RegisterPurchaseUseCase::new(self.docs.repositories.clone(), self.docs.kit.ports.clone())
            .opened_from(invoice_id, self.notes.clone())
            .handle(
                actor,
                RegisterPurchaseRequest {
                    farm: false,
                    retry,
                    producer_id: self.docs.kit.producer,
                    product_id: self.docs.kit.soybean.id,
                    harvest_id: Some(self.docs.kit.harvest.id),
                    quantity: sacks(10),
                    purchased_on: date("2026-03-10"),
                    purchased_at: None,
                    spot_price: None,
                    contract: None,
                    producer_note: None,
                    withholding_tax_ids: None,
                    withholding_reason: None,
                    installments: None,
                },
            )
            .await
            .map(|response| response.data)
    }

    pub(super) async fn buy(&self, invoice_id: Option<Uuid>) -> Result<Purchase, UseCaseError> {
        self.buy_as(&self.docs.owner(), invoice_id, None).await
    }

    pub(super) async fn bill(
        &self,
        invoice_id: Uuid,
    ) -> Result<CreateTitleFromFiscalNoteResponse, UseCaseError> {
        let deps = FromNoteDeps {
            repositories: self.docs.repositories.clone(),
            ports: self.docs.kit.ports.clone(),
            notes: self.notes.clone(),
            titles: self.docs.repositories.fiscal_note_titles.clone(),
        };
        let draft = TitleDraftFromFiscalNoteUseCase::new(deps.clone())
            .handle(
                &self.docs.owner(),
                TitleDraftRequest {
                    invoice_id,
                    today: date("2026-11-07"),
                },
            )
            .await?;
        CreateTitleFromFiscalNoteUseCase::new(deps)
            .handle(
                &self.docs.owner(),
                CreateTitleFromFiscalNoteRequest {
                    invoice_id,
                    category_id: self.docs.expense.id(),
                    description: None,
                    draft_sha256: draft.draft_sha256,
                    confirm_duplicate: true,
                },
            )
            .await
    }

    /// The key fiscal's link holds while it reads finance.
    pub(super) async fn hold(&self, invoice_id: Uuid) -> Transaction<'static, Postgres> {
        let mut holder = self.docs.pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('nfe-title:' || $1::text, 0))")
            .bind(invoice_id)
            .execute(&mut *holder)
            .await
            .unwrap();
        holder
    }

    pub(super) async fn waiting(&self, count: i64) {
        tokio::time::timeout(WAIT, async {
            loop {
                let waiting: i64 = sqlx::query_scalar(
                    "SELECT count(*) FROM pg_locks
                     WHERE locktype = 'advisory' AND NOT granted
                       AND database = (SELECT oid FROM pg_database
                                       WHERE datname = current_database())",
                )
                .fetch_one(&self.docs.pool)
                .await
                .unwrap();
                if waiting >= count {
                    return;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("the requests never waited on the note's key");
    }

    pub(super) async fn release(&self, holder: Transaction<'static, Postgres>, count: i64) {
        self.waiting(count).await;
        holder.commit().await.unwrap();
    }

    /// The purchases and the bills saved.
    async fn saved(&self) -> (i64, i64) {
        sqlx::query_as(
            "SELECT (SELECT count(*) FROM finance.purchases WHERE company_id = $1),
                    (SELECT count(*) FROM finance.titles WHERE company_id = $1)",
        )
        .bind(self.docs.company_id())
        .fetch_one(&self.docs.pool)
        .await
        .unwrap()
    }

    async fn holding(&self, invoice_id: Uuid) -> Vec<Uuid> {
        sqlx::query_scalar(
            "SELECT purchase_id FROM finance.purchase_fiscal_notes
             WHERE invoice_id = $1 AND released_at IS NULL",
        )
        .bind(invoice_id)
        .fetch_all(&self.docs.pool)
        .await
        .unwrap()
    }

    /// Undone by the stock, its bill kept when it was being paid.
    async fn undo(&self, mut purchase: Purchase, bill_kept: bool) {
        purchase.undo(bill_kept, None);
        let mut changes = Changes::audited(ActionPerformed::new(
            &self.docs.system(),
            "finance.test",
            "purchase",
            purchase.id(),
        ));
        changes.purchases.push(Stored::Changed(purchase));
        let written = self.docs.repositories.unit_of_work.commit(changes).await;
        assert!(written.unwrap());
    }

    /// The purchase fiscal is told of, and whether it was opened from the note.
    async fn told(&self, invoice_id: Uuid, linked: Option<Uuid>) -> Option<(Uuid, bool)> {
        find_purchase_of_note(&self.docs.pool, self.docs.company_id(), invoice_id, linked)
            .await
            .unwrap()
            .map(|purchase| (purchase.id, purchase.opened_from_note))
    }

    /// As a server that doesn't know the note's table cancels it.
    async fn cancel_as_an_older_server(&self, purchase_id: Uuid) {
        sqlx::query("UPDATE finance.purchases SET status = 'canceled' WHERE id = $1")
            .bind(purchase_id)
            .execute(&self.docs.pool)
            .await
            .unwrap();
    }
}

fn refusal(refused: UseCaseError) -> (&'static str, Option<Uuid>) {
    match refused {
        UseCaseError::Detailed(refusal) => (refusal.code, refusal.purchase_id),
        UseCaseError::Domain(DomainError::Rule { code, .. }) => (code, None),
        other => panic!("{other:?}"),
    }
}

#[sqlx::test(migrations = false)]
async fn two_people_from_the_same_note_save_one_purchase(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;

    let (first, second, ()) = tokio::join!(
        case.buy(Some(invoice_id)),
        case.buy(Some(invoice_id)),
        case.release(holder, 2)
    );

    let (saved, refused) = match (first, second) {
        (Ok(saved), Err(refused)) | (Err(refused), Ok(saved)) => (saved, refused),
        both => panic!("{both:?}"),
    };
    assert_eq!(refusal(refused), ("invoice_has_purchase", Some(saved.id())));
    assert_eq!(case.saved().await, (1, 0));
    let stored = case
        .docs
        .repositories
        .purchases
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
async fn the_same_request_twice_at_once_answers_one_purchase(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let actor = case.docs.owner();
    let retry = RequestKey {
        key: Uuid::now_v7(),
        request_hash: "a".repeat(64),
    };
    let send = || case.buy_as(&actor, Some(invoice_id), Some(retry.clone()));
    let holder = case.hold(invoice_id).await;

    let (first, second, ()) = tokio::join!(send(), send(), case.release(holder, 2));

    assert_eq!(first.unwrap().id(), second.unwrap().id());
    assert_eq!(case.saved().await, (1, 0));
}

#[sqlx::test(migrations = false)]
async fn a_purchase_and_a_bill_of_the_same_note_at_once_save_one(pool: PgPool) {
    let case = Case::new(&pool).await;

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.bill(invoice_id).await
    };
    let (bought, billed, ()) =
        tokio::join!(case.buy(Some(invoice_id)), later, case.release(holder, 2));
    bought.unwrap();
    let refused = refusal(billed.unwrap_err());
    assert_eq!(refused, ("invoice_operation_has_title", None));
    assert_eq!(case.saved().await, (1, 0));

    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let later = async {
        case.waiting(1).await;
        case.buy(Some(invoice_id)).await
    };
    let (billed, bought, ()) = tokio::join!(case.bill(invoice_id), later, case.release(holder, 2));
    assert!(billed.unwrap().created);
    let refused = refusal(bought.unwrap_err());
    assert_eq!(refused, ("invoice_has_title", None));
    assert_eq!(case.saved().await, (1, 1));
}

#[sqlx::test(migrations = false)]
async fn a_purchase_and_a_link_by_hand_at_once_save_one(pool: PgPool) {
    let case = Case::new(&pool).await;
    let by_hand = case.buy(None).await.unwrap().id();
    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let link = async {
        case.waiting(1).await;
        case.link(invoice_id, by_hand);
        holder.commit().await.unwrap();
    };

    let (bought, ()) = tokio::join!(case.buy(Some(invoice_id)), link);

    let refused = refusal(bought.unwrap_err());
    assert_eq!(refused, ("invoice_has_purchase", Some(by_hand)));
    assert_eq!(case.saved().await, (1, 0));
    let told = case.told(invoice_id, Some(by_hand)).await;
    assert_eq!(told, Some((by_hand, false)));
    assert_eq!(case.told(invoice_id, None).await, None);

    case.cancel_as_an_older_server(by_hand).await;
    let opened = case.buy(Some(invoice_id)).await.unwrap().id();
    let told = case.told(invoice_id, Some(by_hand)).await;
    assert_eq!(told, Some((opened, true)));
}

#[sqlx::test(migrations = false)]
async fn a_purchase_an_older_server_canceled_frees_its_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let first = case.buy(Some(invoice_id)).await.unwrap().id();
    case.link(invoice_id, first);

    case.cancel_as_an_older_server(first).await;
    assert_eq!(case.holding(invoice_id).await, [first]);
    assert_eq!(case.told(invoice_id, None).await, None);
    let told = case.told(invoice_id, Some(first)).await;
    assert_eq!(told, Some((first, true)));

    let second = case.buy(Some(invoice_id)).await.unwrap().id();
    assert_eq!(case.holding(invoice_id).await, [second]);
    for linked in [None, Some(first), Some(second)] {
        let told = case.told(invoice_id, linked).await;
        assert_eq!(told, Some((second, true)), "{linked:?}");
    }
    let another_companys = find_purchase_of_note(&pool, Uuid::now_v7(), invoice_id, Some(second))
        .await
        .unwrap();
    assert!(another_companys.is_none());
}

#[sqlx::test(migrations = false)]
async fn a_canceled_purchase_frees_its_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let purchase = case.buy(Some(invoice_id)).await.unwrap();
    let id = purchase.id();

    case.undo(purchase, false).await;

    assert!(case.holding(invoice_id).await.is_empty());
    assert_ne!(case.buy(Some(invoice_id)).await.unwrap().id(), id);
}

/// The stock undid it while its bill was being paid: the note is his until that payment is reversed,
/// which takes the bill too. Linked by hand or opened from the note, it counts the same.
#[sqlx::test(migrations = false)]
async fn a_purchase_undone_while_paid_frees_its_note_with_its_payment(pool: PgPool) {
    let case = Case::new(&pool).await;
    let expense = case.docs.expense.clone();
    for opened in [true, false] {
        let invoice_id = case.note();
        let purchase = case.buy(opened.then_some(invoice_id)).await.unwrap();
        let id = purchase.id();
        case.link(invoice_id, id);
        let bill = case
            .docs
            .title_with(TitleKind::Payable, &expense, TitleOrigin::Purchase(id))
            .await;
        let payment = case.docs.settle(&bill, 40_000, 0, 0).await;
        case.undo(purchase, true).await;
        let status = async || {
            let company_id = case.docs.company_id();
            let told = find_purchase_of_note(&pool, company_id, invoice_id, Some(id)).await;
            told.unwrap().unwrap().status
        };

        assert_eq!(status().await, "reverted");
        let refused = case.buy(Some(invoice_id)).await.unwrap_err();
        assert_eq!(refusal(refused), ("invoice_has_purchase", Some(id)));

        case.docs.reverse(&payment).await;

        assert_eq!(status().await, "canceled");
        assert_eq!(case.told(invoice_id, None).await, None);
        let again = case.buy(Some(invoice_id)).await.unwrap().id();
        assert_ne!(again, id);
        assert_eq!(case.holding(invoice_id).await, [again]);
        assert_eq!(case.told(invoice_id, Some(id)).await, Some((again, true)));
    }
}

#[sqlx::test(migrations = false)]
async fn the_table_itself_keeps_one_purchase_per_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    case.buy(Some(invoice_id)).await.unwrap();
    let another = case.buy(None).await.unwrap().id();

    let refused = sqlx::query(
        "INSERT INTO finance.purchase_fiscal_notes (purchase_id, company_id, invoice_id, number)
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
        Some("purchase_fiscal_notes_invoice_key")
    );
}

/// As fiscal's edit takes them: the other order could stop both when a month is being closed.
#[sqlx::test(migrations = false)]
async fn the_months_are_taken_before_the_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    let invoice_id = case.note();
    let mut holder = case.hold(invoice_id).await;
    let closing = async {
        case.waiting(1).await;
        let free: bool =
            sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(period_key(case.docs.company_id(), date("2026-03-01")))
                .fetch_one(&mut *holder)
                .await
                .unwrap();
        holder.commit().await.unwrap();
        free
    };

    let (bought, free) = tokio::join!(case.buy(Some(invoice_id)), closing);

    bought.unwrap();
    assert!(!free);
}

#[sqlx::test(migrations = false)]
async fn a_note_moved_to_a_closed_month_while_the_purchase_waited_is_refused(pool: PgPool) {
    let case = Case::new(&pool).await;
    let company_id = case.docs.company_id();
    sqlx::query(
        "INSERT INTO finance.month_closes
           (id, company_id, month, closed_by, closed_at, close_cause)
         VALUES (gen_random_uuid(), $1, '2026-02-01', gen_random_uuid(), now(), 'manual')",
    )
    .bind(company_id)
    .execute(&pool)
    .await
    .unwrap();
    let invoice_id = case.note();
    let holder = case.hold(invoice_id).await;
    let moved = async {
        case.waiting(1).await;
        case.notes.change(company_id, invoice_id, |note| {
            note.recorded_month = Some(date("2026-02-01"));
        });
        holder.commit().await.unwrap();
    };

    let (bought, ()) = tokio::join!(case.buy(Some(invoice_id)), moved);

    assert!(matches!(
        bought,
        Err(UseCaseError::PeriodClosed { month, .. }) if month == date("2026-02-01")
    ));
    assert_eq!(case.saved().await, (0, 0));
}

#[sqlx::test(migrations = false)]
async fn the_companys_purge_takes_the_notes_of_its_purchases_and_no_other(pool: PgPool) {
    let case = Case::new(&pool).await;
    let other = Case::new(&pool).await;
    let (gone, kept) = (case.note(), other.note());
    case.buy(Some(gone)).await.unwrap();
    let kept_purchase = other.buy(Some(kept)).await.unwrap().id();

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

    assert!(case.holding(gone).await.is_empty());
    assert_eq!(other.holding(kept).await, [kept_purchase]);
}

#[sqlx::test(migrations = false)]
async fn the_migration_is_taken_back_only_while_no_purchase_came_from_a_note(pool: PgPool) {
    let case = Case::new(&pool).await;
    revert_after(&pool, BEFORE).await;
    reapply_after(&pool, BEFORE).await;
    let invoice_id = case.note();
    let purchase_id = case.buy(Some(invoice_id)).await.unwrap().id();

    let refused = sqlx::raw_sql(DOWN).execute(&pool).await.unwrap_err();

    assert!(
        refused.to_string().contains("would lose which note"),
        "{refused}"
    );
    assert_eq!(case.holding(invoice_id).await, [purchase_id]);
}
